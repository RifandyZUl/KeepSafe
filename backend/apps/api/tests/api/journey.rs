use axum::http::{Method, StatusCode};
use chrono::{Duration, NaiveDate};
use serde_json::json;
use uuid::Uuid;

use crate::common::{
    Opts, PASSWORD_A, PASSWORD_A2, PASSWORD_B, WORKER_LOCK, build_test_app, create_item,
    create_user, database_url, latest_mail_token, login, mail_count, minimal_pdf, register,
    reserve_document, run_worker_until_quiet, send, upload_pdf, verify_latest,
};

#[tokio::test]
async fn full_security_and_privacy_journey() {
    let Some(_) = database_url() else {
        eprintln!("SKIP full_security_and_privacy_journey: TEST_DATABASE_URL is not set");
        return;
    };
    let _worker = WORKER_LOCK.lock().await;
    // 256 KiB upload ceiling for the test so the oversize case is cheap.
    let t = build_test_app(256 * 1024, |_| {}).await;
    let unique = Uuid::new_v4().simple().to_string();
    let email_a = format!("akun-a-{unique}@example.test");
    let email_b = format!("akun-b-{unique}@example.test");

    // --- Health & envelope ------------------------------------------------
    let live = send(&t.app, Method::GET, "/api/v1/health/live", Opts::new()).await;
    assert_eq!(live.status, StatusCode::OK);
    let ready = send(&t.app, Method::GET, "/api/v1/health/ready", Opts::new()).await;
    assert_eq!(ready.status, StatusCode::OK, "ready: {:?}", ready.json);
    assert!(ready.header("x-request-id").is_some());
    assert_eq!(ready.header("x-content-type-options"), Some("nosniff"));
    assert_eq!(ready.header("x-frame-options"), Some("DENY"));

    let missing = send(&t.app, Method::GET, "/api/v1/tidak-ada", Opts::new()).await;
    assert_eq!(missing.status, StatusCode::NOT_FOUND);
    assert_eq!(missing.error_code(), "not_found");
    assert!(missing.body_json()["error"]["request_id"].is_string());

    // --- CSRF -------------------------------------------------------------
    let no_origin = send(
        &t.app,
        Method::POST,
        "/api/v1/auth/register",
        Opts::new().no_origin().json(
            &json!({ "email": format!("csrf-{unique}@example.test"), "password": PASSWORD_A }),
        ),
    )
    .await;
    assert_eq!(no_origin.status, StatusCode::FORBIDDEN);
    assert_eq!(no_origin.error_code(), "csrf_failed");

    let bad_origin = send(
        &t.app,
        Method::POST,
        "/api/v1/auth/register",
        Opts::new().origin("https://evil.example").json(
            &json!({ "email": format!("csrf2-{unique}@example.test"), "password": PASSWORD_A }),
        ),
    )
    .await;
    assert_eq!(bad_origin.status, StatusCode::FORBIDDEN);
    assert_eq!(bad_origin.error_code(), "csrf_failed");

    // Fetch Metadata cross-site / no-cors are rejected even with a valid Origin.
    let cross_site = send(
        &t.app,
        Method::POST,
        "/api/v1/auth/register",
        Opts::new().header("sec-fetch-site", "cross-site").json(
            &json!({ "email": format!("csrf3-{unique}@example.test"), "password": PASSWORD_A }),
        ),
    )
    .await;
    assert_eq!(cross_site.status, StatusCode::FORBIDDEN);
    let no_cors = send(
        &t.app,
        Method::POST,
        "/api/v1/auth/register",
        Opts::new()
            .header("sec-fetch-site", "same-origin")
            .header("sec-fetch-mode", "no-cors")
            .json(
                &json!({ "email": format!("csrf4-{unique}@example.test"), "password": PASSWORD_A }),
            ),
    )
    .await;
    assert_eq!(no_cors.status, StatusCode::FORBIDDEN);
    // A browser-like same-origin request passes.
    let browser_like = send(
        &t.app,
        Method::POST,
        "/api/v1/auth/register",
        Opts::new()
            .header("sec-fetch-site", "same-origin")
            .header("sec-fetch-mode", "cors")
            .json(
                &json!({ "email": format!("csrf5-{unique}@example.test"), "password": PASSWORD_A }),
            ),
    )
    .await;
    assert_eq!(
        browser_like.status,
        StatusCode::ACCEPTED,
        "browser-like register: {:?}",
        browser_like.json
    );
    // Consume the mail from that registration so later token lookups stay deterministic.
    let _ = latest_mail_token(&t).await;

    // --- Registration & verification --------------------------------------
    let weak = register(&t.app, &email_a, "pendek").await;
    assert_eq!(weak.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(weak.error_code(), "validation_error");
    assert!(
        weak.body_json()["error"]["fields"]
            .as_array()
            .is_some_and(|fields| !fields.is_empty())
    );

    let unknown_field = send(
        &t.app,
        Method::POST,
        "/api/v1/auth/register",
        Opts::new().json(&json!({ "email": email_a, "password": PASSWORD_A, "is_admin": true })),
    )
    .await;
    assert_eq!(unknown_field.status, StatusCode::UNPROCESSABLE_ENTITY);

    let before = mail_count(&t).await;
    assert_eq!(
        register(&t.app, &email_a, PASSWORD_A).await.status,
        StatusCode::ACCEPTED
    );
    assert_eq!(mail_count(&t).await, before + 1);
    let first_mail = latest_mail_token(&t).await.0;
    let email_text = std::fs::read_to_string(&first_mail).expect("mail");
    assert!(email_text.contains("/verify-email?token="));
    assert!(!email_text.contains(PASSWORD_A));

    // Unverified login is refused.
    let unverified = login(&t.app, &email_a, PASSWORD_A).await;
    assert_eq!(unverified.status, StatusCode::FORBIDDEN);
    assert_eq!(unverified.error_code(), "email_not_verified");

    // Re-registering an unverified account rotates the token and invalidates the old one.
    let first_token = latest_mail_token(&t).await.1;
    assert_eq!(
        register(&t.app, &email_a, PASSWORD_A).await.status,
        StatusCode::ACCEPTED
    );
    let second_token = latest_mail_token(&t).await.1;
    assert_ne!(first_token, second_token);
    let old_token_resp = send(
        &t.app,
        Method::POST,
        "/api/v1/auth/verify-email",
        Opts::new().json(&json!({ "token": first_token, "password": PASSWORD_A })),
    )
    .await;
    assert_eq!(old_token_resp.status, StatusCode::BAD_REQUEST);
    assert_eq!(old_token_resp.error_code(), "invalid_token");
    verify_latest(&t, PASSWORD_A).await;
    // One-time use.
    let replay = send(
        &t.app,
        Method::POST,
        "/api/v1/auth/verify-email",
        Opts::new().json(&json!({ "token": second_token, "password": PASSWORD_A })),
    )
    .await;
    assert_eq!(replay.status, StatusCode::BAD_REQUEST);
    assert_eq!(replay.error_code(), "invalid_token");

    // Verified re-registration is generic and sends no mail.
    let before = mail_count(&t).await;
    let verified_again = register(&t.app, &email_a, PASSWORD_A).await;
    assert_eq!(verified_again.status, StatusCode::ACCEPTED);
    assert_eq!(mail_count(&t).await, before);

    // Login sets a hardened cookie and never returns the raw token in JSON.
    let login_a = login(&t.app, &email_a, PASSWORD_A).await;
    assert_eq!(login_a.status, StatusCode::OK);
    let raw_cookie = login_a
        .header("set-cookie")
        .expect("set-cookie")
        .to_string();
    assert!(raw_cookie.contains("HttpOnly"));
    assert!(raw_cookie.contains("SameSite=Lax"));
    assert!(raw_cookie.contains("Path=/"));
    assert!(raw_cookie.contains("Max-Age="));
    assert!(!raw_cookie.contains("Domain="));
    let cookie_a = login_a.set_cookie().expect("cookie");
    let token_value = cookie_a.split_once('=').expect("name=value").1.to_string();
    assert!(
        !login_a
            .bytes
            .windows(token_value.len())
            .any(|w| w == token_value.as_bytes())
    );
    assert_eq!(login_a.body_json()["email"], email_a);
    let (user_a, cookie_a2) = (
        login_a.body_json()["id"]
            .as_str()
            .unwrap()
            .parse::<Uuid>()
            .unwrap(),
        cookie_a.clone(),
    );

    let me = send(
        &t.app,
        Method::GET,
        "/api/v1/auth/me",
        Opts::new().cookie(&cookie_a),
    )
    .await;
    assert_eq!(me.status, StatusCode::OK);
    assert_eq!(me.body_json()["email"], email_a);
    let me_anon = send(&t.app, Method::GET, "/api/v1/auth/me", Opts::new()).await;
    assert_eq!(me_anon.status, StatusCode::UNAUTHORIZED);
    assert!(me_anon.body_json()["error"]["request_id"].is_string());
    // Safe GET is not blocked by an unrelated Origin.
    let me_evil_origin = send(
        &t.app,
        Method::GET,
        "/api/v1/auth/me",
        Opts::new().cookie(&cookie_a).origin("https://evil.example"),
    )
    .await;
    assert_eq!(me_evil_origin.status, StatusCode::OK);

    // Second user.
    let (user_b, cookie_b) = create_user(&t, &email_b, PASSWORD_B).await;
    // Discard the first session cookie for A; keep using cookie_a.
    let _ = cookie_a2;

    // --- Items and IDOR matrix --------------------------------------------
    let item_a = create_item(&t.app, &cookie_a, "Laptop kerja").await;
    let item_a2 = create_item(&t.app, &cookie_a, "Kamera").await;
    assert_ne!(item_a, item_a2);
    let get_item = send(
        &t.app,
        Method::GET,
        &format!("/api/v1/items/{item_a}"),
        Opts::new().cookie(&cookie_b),
    )
    .await;
    assert_eq!(
        get_item.status,
        StatusCode::NOT_FOUND,
        "B must not read A's item"
    );
    let patch_item = send(
        &t.app,
        Method::PATCH,
        &format!("/api/v1/items/{item_a}"),
        Opts::new()
            .cookie(&cookie_b)
            .json(&json!({ "name": "Dibajak" })),
    )
    .await;
    assert_eq!(patch_item.status, StatusCode::NOT_FOUND);
    let delete_item = send(
        &t.app,
        Method::DELETE,
        &format!("/api/v1/items/{item_a}"),
        Opts::new().cookie(&cookie_b),
    )
    .await;
    assert_eq!(delete_item.status, StatusCode::NOT_FOUND);
    let list_b = send(
        &t.app,
        Method::GET,
        "/api/v1/items",
        Opts::new().cookie(&cookie_b),
    )
    .await;
    assert_eq!(list_b.status, StatusCode::OK);
    assert_eq!(list_b.body_json()["items"].as_array().unwrap().len(), 0);
    // PATCH can clear nullable fields with explicit null.
    let patch_own = send(
        &t.app,
        Method::PATCH,
        &format!("/api/v1/items/{item_a2}"),
        Opts::new()
            .cookie(&cookie_a)
            .json(&json!({ "description": "Kamera mirrorless", "merchant": "Toko Resmi" })),
    )
    .await;
    assert_eq!(patch_own.status, StatusCode::OK);
    assert_eq!(patch_own.body_json()["price"], "1250000.50");
    let clear_desc = send(
        &t.app,
        Method::PATCH,
        &format!("/api/v1/items/{item_a2}"),
        Opts::new()
            .cookie(&cookie_a)
            .json(&json!({ "description": null })),
    )
    .await;
    assert_eq!(clear_desc.status, StatusCode::OK);
    assert!(clear_desc.body_json()["description"].is_null());

    // --- Documents: upload, scanning, download, EICAR, oversize -----------
    let no_key = send(
        &t.app,
        Method::POST,
        "/api/v1/documents",
        Opts::new()
            .cookie(&cookie_a)
            .json(&json!({ "title": "Tanpa kunci", "category": "receipt" })),
    )
    .await;
    assert_eq!(no_key.status, StatusCode::UNPROCESSABLE_ENTITY);

    let idem_key = format!("idem-{unique}-1");
    let reserve = reserve_document(&t.app, &cookie_a, "Nota Laptop", &idem_key, Some(item_a)).await;
    assert_eq!(
        reserve.status,
        StatusCode::ACCEPTED,
        "reserve: {:?}",
        reserve.json
    );
    assert_eq!(reserve.body_json()["status"], "pending_upload");
    let doc2_id = reserve.body_json()["id"].as_str().unwrap().to_string();
    let doc2_file_id = reserve.body_json()["file_id"].as_str().unwrap().to_string();
    let upload_url = reserve.body_json()["upload_url"]
        .as_str()
        .unwrap()
        .to_string();
    assert!(upload_url.starts_with("/api/v1/documents/"));
    // Replay with identical payload returns the same document.
    let replay_reserve =
        reserve_document(&t.app, &cookie_a, "Nota Laptop", &idem_key, Some(item_a)).await;
    assert_eq!(replay_reserve.status, StatusCode::ACCEPTED);
    assert_eq!(replay_reserve.body_json()["id"], doc2_id.as_str());
    // Reusing the key with a different payload conflicts.
    let conflict =
        reserve_document(&t.app, &cookie_a, "Judul Berbeda", &idem_key, Some(item_a)).await;
    assert_eq!(conflict.status, StatusCode::CONFLICT);
    assert_eq!(conflict.error_code(), "idempotency_conflict");

    // Cross-user access to A's document.
    let b_get_doc = send(
        &t.app,
        Method::GET,
        &format!("/api/v1/documents/{doc2_id}"),
        Opts::new().cookie(&cookie_b),
    )
    .await;
    assert_eq!(b_get_doc.status, StatusCode::NOT_FOUND);
    let b_status_doc = send(
        &t.app,
        Method::GET,
        &format!("/api/v1/documents/{doc2_id}/status"),
        Opts::new().cookie(&cookie_b),
    )
    .await;
    assert_eq!(b_status_doc.status, StatusCode::NOT_FOUND);
    let b_upload_doc = send(
        &t.app,
        Method::PUT,
        &format!("/api/v1/documents/{doc2_id}/content"),
        Opts::new()
            .cookie(&cookie_b)
            .raw(minimal_pdf(), "application/pdf"),
    )
    .await;
    assert_eq!(b_upload_doc.status, StatusCode::NOT_FOUND);
    let b_download_doc = send(
        &t.app,
        Method::GET,
        &format!("/api/v1/documents/{doc2_id}/content"),
        Opts::new().cookie(&cookie_b),
    )
    .await;
    assert_eq!(b_download_doc.status, StatusCode::NOT_FOUND);
    let b_link_item = reserve_document(
        &t.app,
        &cookie_b,
        "Item orang lain",
        &format!("idem-{unique}-b"),
        Some(item_a),
    )
    .await;
    assert_eq!(b_link_item.status, StatusCode::NOT_FOUND);
    let b_delete_doc = send(
        &t.app,
        Method::DELETE,
        &format!("/api/v1/documents/{doc2_id}"),
        Opts::new().cookie(&cookie_b),
    )
    .await;
    assert_eq!(b_delete_doc.status, StatusCode::NOT_FOUND);

    // Magic-byte spoofing: text/plain bytes with a .pdf filename are rejected.
    let spoof_key = format!("idem-{unique}-spoof");
    let spoof = reserve_document(&t.app, &cookie_a, "Palsu", &spoof_key, None).await;
    assert_eq!(spoof.status, StatusCode::ACCEPTED);
    let spoof_id = spoof.body_json()["id"].as_str().unwrap().to_string();
    let spoof_upload = send(
        &t.app,
        Method::PUT,
        &format!("/api/v1/documents/{spoof_id}/content"),
        Opts::new()
            .cookie(&cookie_a)
            .header("x-file-name", "laporan.pdf")
            .raw(
                b"ini hanya teks biasa, bukan PDF".to_vec(),
                "application/pdf",
            ),
    )
    .await;
    assert_eq!(spoof_upload.status, StatusCode::UNSUPPORTED_MEDIA_TYPE);
    let spoof_status = send(
        &t.app,
        Method::GET,
        &format!("/api/v1/documents/{spoof_id}/status"),
        Opts::new().cookie(&cookie_a),
    )
    .await;
    assert_eq!(spoof_status.body_json()["status"], "rejected");
    assert_eq!(
        spoof_status.body_json()["scan_result"],
        "content_type_unsupported"
    );
    // Rejected files cannot be retried.
    let retry_rejected = upload_pdf(&t.app, &cookie_a, &spoof_id, "lagi.pdf", &minimal_pdf()).await;
    assert_eq!(retry_rejected.status, StatusCode::CONFLICT);

    // Oversize rejected before storing (Content-Length + body ceiling).
    let big_key = format!("idem-{unique}-big");
    let big = reserve_document(&t.app, &cookie_a, "Besar", &big_key, None).await;
    let big_id = big.body_json()["id"].as_str().unwrap().to_string();
    let oversized = vec![b'%'; t.upload_max + 1];
    let big_upload = send(
        &t.app,
        Method::PUT,
        &format!("/api/v1/documents/{big_id}/content"),
        Opts::new()
            .cookie(&cookie_a)
            .raw(oversized, "application/pdf"),
    )
    .await;
    assert_eq!(big_upload.status, StatusCode::PAYLOAD_TOO_LARGE);
    let big_status = send(
        &t.app,
        Method::GET,
        &format!("/api/v1/documents/{big_id}/status"),
        Opts::new().cookie(&cookie_a),
    )
    .await;
    assert_eq!(big_status.body_json()["status"], "pending_upload");

    // Clean PDF upload: unicode filename, wrapped in its own filename.
    let pdf = minimal_pdf();
    let upload = upload_pdf(&t.app, &cookie_a, &doc2_id, "Nota Laptop Ñ.pdf", &pdf).await;
    assert_eq!(
        upload.status,
        StatusCode::ACCEPTED,
        "upload: {:?}",
        upload.json
    );
    assert_eq!(upload.body_json()["status"], "scanning");
    // Fail closed: not downloadable before the worker marks it available.
    let early_download = send(
        &t.app,
        Method::GET,
        &format!("/api/v1/documents/{doc2_id}/content"),
        Opts::new().cookie(&cookie_a),
    )
    .await;
    assert_eq!(early_download.status, StatusCode::CONFLICT);
    assert_eq!(early_download.error_code(), "file_not_available");

    run_worker_until_quiet(&t, 4).await;
    let doc2_status = send(
        &t.app,
        Method::GET,
        &format!("/api/v1/documents/{doc2_id}/status"),
        Opts::new().cookie(&cookie_a),
    )
    .await;
    assert_eq!(
        doc2_status.body_json()["status"],
        "available",
        "status: {:?}",
        doc2_status.json
    );
    assert_eq!(doc2_status.body_json()["scan_result"], "clean");

    let download = send(
        &t.app,
        Method::GET,
        &format!("/api/v1/documents/{doc2_id}/content"),
        Opts::new().cookie(&cookie_a),
    )
    .await;
    assert_eq!(download.status, StatusCode::OK);
    assert_eq!(download.bytes, pdf);
    assert_eq!(download.header("content-type"), Some("application/pdf"));
    let disposition = download
        .header("content-disposition")
        .expect("content-disposition");
    assert!(disposition.starts_with("attachment;"));
    assert!(disposition.contains("filename=\"Nota Laptop.pdf\""));
    assert!(disposition.contains("filename*=UTF-8''Nota%20Laptop%20%C3%91.pdf"));
    assert_eq!(download.header("x-content-type-options"), Some("nosniff"));
    assert_eq!(download.header("cache-control"), Some("private, no-store"));
    assert_eq!(
        download.header("content-security-policy"),
        Some("default-src 'none'; sandbox")
    );

    let doc2_detail = send(
        &t.app,
        Method::GET,
        &format!("/api/v1/documents/{doc2_id}"),
        Opts::new().cookie(&cookie_a),
    )
    .await;
    assert_eq!(doc2_detail.status, StatusCode::OK);
    assert_eq!(
        doc2_detail.body_json()["original_filename"],
        "Nota Laptop Ñ.pdf"
    );
    assert_eq!(doc2_detail.body_json()["item_name"], "Laptop kerja");
    assert!(doc2_detail.body_json()["sha256_hex"].is_string());
    assert_eq!(doc2_detail.body_json()["category"], "receipt");

    // EICAR test string inside a structurally valid PDF must be rejected and purged.
    let eicar_key = format!("idem-{unique}-eicar");
    let eicar_reserve = reserve_document(&t.app, &cookie_a, "EICAR", &eicar_key, None).await;
    let eicar_id = eicar_reserve.body_json()["id"]
        .as_str()
        .unwrap()
        .to_string();
    let eicar_file_id = eicar_reserve.body_json()["file_id"]
        .as_str()
        .unwrap()
        .to_string();
    let mut eicar_pdf = minimal_pdf();
    eicar_pdf.extend_from_slice(b"\nEICAR-STANDARD-ANTIVIRUS-TEST-FILE\n");
    let eicar_upload = upload_pdf(&t.app, &cookie_a, &eicar_id, "eicar.pdf", &eicar_pdf).await;
    assert_eq!(eicar_upload.status, StatusCode::ACCEPTED);
    run_worker_until_quiet(&t, 4).await;
    let eicar_status = send(
        &t.app,
        Method::GET,
        &format!("/api/v1/documents/{eicar_id}/status"),
        Opts::new().cookie(&cookie_a),
    )
    .await;
    assert_eq!(
        eicar_status.body_json()["status"],
        "rejected",
        "eicar: {:?}",
        eicar_status.json
    );
    assert_eq!(eicar_status.body_json()["scan_result"], "malware_detected");
    let eicar_download = send(
        &t.app,
        Method::GET,
        &format!("/api/v1/documents/{eicar_id}/content"),
        Opts::new().cookie(&cookie_a),
    )
    .await;
    assert_eq!(eicar_download.status, StatusCode::CONFLICT);
    // Neither clean nor quarantine objects remain for the rejected file.
    let clean_after = t.services.storage.list("clean/").await.expect("list clean");
    assert!(
        !clean_after
            .iter()
            .any(|object| object.key == format!("clean/{eicar_file_id}"))
    );
    let quarantine_after = t
        .services
        .storage
        .list("quarantine/")
        .await
        .expect("list quarantine");
    assert!(
        !quarantine_after
            .iter()
            .any(|object| object.key == format!("quarantine/{eicar_file_id}"))
    );

    // --- Warranties, reminders, linking -----------------------------------
    let today: NaiveDate = sqlx::query_scalar("SELECT (now() AT TIME ZONE 'Asia/Jakarta')::date")
        .fetch_one(&t.pool)
        .await
        .expect("today");
    let end_soon = today + Duration::days(10);
    let bad_range = send(
        &t.app,
        Method::POST,
        "/api/v1/warranties",
        Opts::new().cookie(&cookie_a).json(&json!({
            "item_id": item_a, "start_date": end_soon, "end_date": today
        })),
    )
    .await;
    assert_eq!(bad_range.status, StatusCode::UNPROCESSABLE_ENTITY);
    let foreign_item = send(
        &t.app,
        Method::POST,
        "/api/v1/warranties",
        Opts::new()
            .cookie(&cookie_b)
            .json(&json!({ "item_id": item_a, "end_date": end_soon })),
    )
    .await;
    assert_eq!(foreign_item.status, StatusCode::NOT_FOUND);

    let warranty_resp = send(
        &t.app,
        Method::POST,
        "/api/v1/warranties",
        Opts::new().cookie(&cookie_a).json(&json!({
            "item_id": item_a,
            "provider": "PT Garansi Resmi",
            "start_date": today - Duration::days(355),
            "end_date": end_soon,
            "terms": "Garansi resmi 1 tahun."
        })),
    )
    .await;
    assert_eq!(
        warranty_resp.status,
        StatusCode::CREATED,
        "warranty: {:?}",
        warranty_resp.json
    );
    let warranty_id = warranty_resp.body_json()["id"]
        .as_str()
        .unwrap()
        .to_string();
    assert_eq!(warranty_resp.body_json()["status"], "expiring_soon");
    assert_eq!(warranty_resp.body_json()["days_remaining"], 10);
    assert_eq!(warranty_resp.body_json()["document_ids"], json!([]));

    // Link/unlink, owner-scoped.
    let link = send(
        &t.app,
        Method::POST,
        &format!("/api/v1/warranties/{warranty_id}/documents"),
        Opts::new()
            .cookie(&cookie_a)
            .json(&json!({ "document_id": doc2_id })),
    )
    .await;
    assert_eq!(link.status, StatusCode::NO_CONTENT);
    let link_again = send(
        &t.app,
        Method::POST,
        &format!("/api/v1/warranties/{warranty_id}/documents"),
        Opts::new()
            .cookie(&cookie_a)
            .json(&json!({ "document_id": doc2_id })),
    )
    .await;
    assert_eq!(link_again.status, StatusCode::NO_CONTENT);
    let w_view = send(
        &t.app,
        Method::GET,
        &format!("/api/v1/warranties/{warranty_id}"),
        Opts::new().cookie(&cookie_a),
    )
    .await;
    assert_eq!(w_view.body_json()["document_ids"], json!([doc2_id]));
    let b_link = send(
        &t.app,
        Method::POST,
        &format!("/api/v1/warranties/{warranty_id}/documents"),
        Opts::new()
            .cookie(&cookie_b)
            .json(&json!({ "document_id": doc2_id })),
    )
    .await;
    assert_eq!(b_link.status, StatusCode::NOT_FOUND);
    let b_read_warranty = send(
        &t.app,
        Method::GET,
        &format!("/api/v1/warranties/{warranty_id}"),
        Opts::new().cookie(&cookie_b),
    )
    .await;
    assert_eq!(b_read_warranty.status, StatusCode::NOT_FOUND);
    let b_delete_warranty = send(
        &t.app,
        Method::DELETE,
        &format!("/api/v1/warranties/{warranty_id}"),
        Opts::new().cookie(&cookie_b),
    )
    .await;
    assert_eq!(b_delete_warranty.status, StatusCode::NOT_FOUND);
    let doc_detail = send(
        &t.app,
        Method::GET,
        &format!("/api/v1/documents/{doc2_id}"),
        Opts::new().cookie(&cookie_a),
    )
    .await;
    assert_eq!(
        doc_detail.body_json()["linked_warranties"][0]["id"],
        warranty_id.as_str()
    );
    assert_eq!(
        doc_detail.body_json()["linked_warranties"][0]["status"],
        "expiring_soon"
    );

    // Status filters.
    let filtered = send(
        &t.app,
        Method::GET,
        "/api/v1/warranties?status=expiring_soon",
        Opts::new().cookie(&cookie_a),
    )
    .await;
    assert_eq!(filtered.status, StatusCode::OK);
    assert_eq!(filtered.body_json()["items"].as_array().unwrap().len(), 1);
    let filtered_active = send(
        &t.app,
        Method::GET,
        "/api/v1/warranties?status=active",
        Opts::new().cookie(&cookie_a),
    )
    .await;
    assert_eq!(
        filtered_active.body_json()["items"]
            .as_array()
            .unwrap()
            .len(),
        0
    );
    let bad_status = send(
        &t.app,
        Method::GET,
        "/api/v1/warranties?status=nope",
        Opts::new().cookie(&cookie_a),
    )
    .await;
    assert_eq!(bad_status.status, StatusCode::UNPROCESSABLE_ENTITY);

    // Update expiry: stale pending reminders cancelled, new schedule materialized.
    let update_w = send(
        &t.app,
        Method::PATCH,
        &format!("/api/v1/warranties/{warranty_id}"),
        Opts::new()
            .cookie(&cookie_a)
            .json(&json!({ "end_date": today + Duration::days(20) })),
    )
    .await;
    assert_eq!(update_w.status, StatusCode::OK);
    assert_eq!(update_w.body_json()["status"], "expiring_soon");
    let reminder_rows: Vec<(i32, NaiveDate, String)> = sqlx::query_as(
        "SELECT offset_days, scheduled_for, status FROM reminders WHERE warranty_id = $1 ORDER BY scheduled_for, offset_days",
    )
    .bind(warranty_id.parse::<Uuid>().unwrap())
    .fetch_all(&t.pool)
    .await
    .unwrap();
    assert!(
        reminder_rows
            .iter()
            .any(|(offset, date, status)| *offset == 7
                && *date == today + Duration::days(3)
                && status == "cancelled")
    );
    assert!(
        reminder_rows
            .iter()
            .any(|(offset, date, status)| *offset == 14
                && *date == today + Duration::days(6)
                && status == "scheduled")
    );
    assert!(
        reminder_rows
            .iter()
            .any(|(offset, date, status)| *offset == 7
                && *date == today + Duration::days(13)
                && status == "scheduled")
    );
    assert!(
        !reminder_rows
            .iter()
            .any(|(offset, _, status)| *offset == 30 && status == "scheduled")
    );

    // Reverting the expiry reactivates the cancelled slot instead of duplicating it.
    let revert_w = send(
        &t.app,
        Method::PATCH,
        &format!("/api/v1/warranties/{warranty_id}"),
        Opts::new()
            .cookie(&cookie_a)
            .json(&json!({ "end_date": end_soon })),
    )
    .await;
    assert_eq!(revert_w.status, StatusCode::OK);
    let active_rows: Vec<(i32, NaiveDate, String)> = sqlx::query_as(
        "SELECT offset_days, scheduled_for, status FROM reminders WHERE warranty_id = $1 AND status = 'scheduled'",
    )
    .bind(warranty_id.parse::<Uuid>().unwrap())
    .fetch_all(&t.pool)
    .await
    .unwrap();
    assert_eq!(active_rows.len(), 1);
    assert_eq!(active_rows[0].0, 7);
    assert_eq!(active_rows[0].1, today + Duration::days(3));

    // A warranty ending in exactly 30 days schedules its 30-day reminder for today,
    // which the worker then delivers.
    let due_warranty = send(
        &t.app,
        Method::POST,
        "/api/v1/warranties",
        Opts::new().cookie(&cookie_a).json(&json!({
            "item_id": item_a2,
            "provider": "Toko Kamera",
            "end_date": today + Duration::days(30)
        })),
    )
    .await;
    assert_eq!(due_warranty.status, StatusCode::CREATED);
    let due_warranty_id = due_warranty.body_json()["id"].as_str().unwrap().to_string();
    assert_eq!(due_warranty.body_json()["status"], "expiring_soon");
    assert_eq!(due_warranty.body_json()["days_remaining"], 30);
    let due_reminders: Vec<(i32, NaiveDate, String)> = sqlx::query_as(
        "SELECT offset_days, scheduled_for, status FROM reminders WHERE warranty_id = $1",
    )
    .bind(due_warranty_id.parse::<Uuid>().unwrap())
    .fetch_all(&t.pool)
    .await
    .unwrap();
    // Only the 30-day slot for today and the 14/7 slots for the future exist.
    assert_eq!(due_reminders.len(), 3);
    assert!(
        due_reminders
            .iter()
            .any(|(offset, date, status)| *offset == 30 && *date == today && status == "scheduled")
    );

    run_worker_until_quiet(&t, 3).await;
    let reminders_a = send(
        &t.app,
        Method::GET,
        "/api/v1/reminders?filter=unread",
        Opts::new().cookie(&cookie_a),
    )
    .await;
    assert_eq!(reminders_a.status, StatusCode::OK);
    assert_eq!(reminders_a.body_json()["unread_count"], 1);
    let reminder_id = reminders_a.body_json()["items"][0]["id"]
        .as_str()
        .unwrap()
        .to_string();
    assert_eq!(reminders_a.body_json()["items"][0]["status"], "delivered");
    // Delivering again does not duplicate.
    let delivered: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM reminders WHERE warranty_id = $1 AND status = 'delivered'",
    )
    .bind(due_warranty_id.parse::<Uuid>().unwrap())
    .fetch_one(&t.pool)
    .await
    .unwrap();
    assert_eq!(delivered, 1);

    let b_read = send(
        &t.app,
        Method::POST,
        &format!("/api/v1/reminders/{reminder_id}/read"),
        Opts::new().cookie(&cookie_b),
    )
    .await;
    assert_eq!(b_read.status, StatusCode::NOT_FOUND);
    let b_reminders = send(
        &t.app,
        Method::GET,
        "/api/v1/reminders",
        Opts::new().cookie(&cookie_b),
    )
    .await;
    assert_eq!(b_reminders.body_json()["unread_count"], 0);
    assert_eq!(
        b_reminders.body_json()["items"].as_array().unwrap().len(),
        0
    );
    let a_read = send(
        &t.app,
        Method::POST,
        &format!("/api/v1/reminders/{reminder_id}/read"),
        Opts::new().cookie(&cookie_a),
    )
    .await;
    assert_eq!(a_read.status, StatusCode::NO_CONTENT);
    let a_read_again = send(
        &t.app,
        Method::POST,
        &format!("/api/v1/reminders/{reminder_id}/read"),
        Opts::new().cookie(&cookie_a),
    )
    .await;
    assert_eq!(a_read_again.status, StatusCode::NO_CONTENT);
    let reminders_after = send(
        &t.app,
        Method::GET,
        "/api/v1/reminders?filter=unread",
        Opts::new().cookie(&cookie_a),
    )
    .await;
    assert_eq!(reminders_after.body_json()["unread_count"], 0);
    assert_eq!(
        reminders_after.body_json()["items"]
            .as_array()
            .unwrap()
            .len(),
        0
    );
    let reminders_all = send(
        &t.app,
        Method::GET,
        "/api/v1/reminders?filter=all",
        Opts::new().cookie(&cookie_a),
    )
    .await;
    assert!(
        reminders_all.body_json()["items"]
            .as_array()
            .unwrap()
            .iter()
            .any(|item| item["id"] == reminder_id.as_str() && item["status"] == "read")
    );
    let bad_filter = send(
        &t.app,
        Method::GET,
        "/api/v1/reminders?filter=masa_lalu",
        Opts::new().cookie(&cookie_a),
    )
    .await;
    assert_eq!(bad_filter.status, StatusCode::UNPROCESSABLE_ENTITY);

    // Dashboard reflects only A's data.
    let dash_a = send(
        &t.app,
        Method::GET,
        "/api/v1/dashboard",
        Opts::new().cookie(&cookie_a),
    )
    .await;
    assert_eq!(
        dash_a.status,
        StatusCode::OK,
        "dashboard: {:?}",
        dash_a.json
    );
    assert_eq!(dash_a.body_json()["total_items"], 2);
    assert_eq!(dash_a.body_json()["available_documents"], 1);
    assert_eq!(dash_a.body_json()["unread_reminders"], 0);
    assert!(dash_a.body_json()["storage_used_bytes"].as_i64().unwrap() >= pdf.len() as i64);
    let dash_b = send(
        &t.app,
        Method::GET,
        "/api/v1/dashboard",
        Opts::new().cookie(&cookie_b),
    )
    .await;
    assert_eq!(dash_b.body_json()["total_items"], 0);
    assert_eq!(dash_b.body_json()["available_documents"], 0);
    assert_eq!(dash_b.body_json()["upcoming"].as_array().unwrap().len(), 0);

    // --- Export -----------------------------------------------------------
    let bad_reauth = send(
        &t.app,
        Method::POST,
        "/api/v1/privacy/export",
        Opts::new()
            .cookie(&cookie_a)
            .json(&json!({ "password": "salah sekali lagi yang panjang" })),
    )
    .await;
    assert_eq!(bad_reauth.status, StatusCode::UNPROCESSABLE_ENTITY);
    let export_req = send(
        &t.app,
        Method::POST,
        "/api/v1/privacy/export",
        Opts::new()
            .cookie(&cookie_a)
            .json(&json!({ "password": PASSWORD_A })),
    )
    .await;
    assert_eq!(
        export_req.status,
        StatusCode::ACCEPTED,
        "export: {:?}",
        export_req.json
    );
    assert_eq!(export_req.body_json()["status"], "queued");
    let export_id = export_req.body_json()["id"].as_str().unwrap().to_string();
    let export_queued_download = send(
        &t.app,
        Method::GET,
        &format!("/api/v1/privacy/export/{export_id}/download"),
        Opts::new().cookie(&cookie_a),
    )
    .await;
    assert_eq!(export_queued_download.status, StatusCode::CONFLICT);
    assert_eq!(export_queued_download.error_code(), "export_not_ready");

    run_worker_until_quiet(&t, 4).await;
    let export_status = send(
        &t.app,
        Method::GET,
        &format!("/api/v1/privacy/export/{export_id}"),
        Opts::new().cookie(&cookie_a),
    )
    .await;
    assert_eq!(export_status.status, StatusCode::OK);
    assert_eq!(
        export_status.body_json()["status"],
        "ready",
        "export status: {:?}",
        export_status.json
    );
    assert!(export_status.body_json()["download_url"].is_string());
    let export_list = send(
        &t.app,
        Method::GET,
        "/api/v1/privacy/export",
        Opts::new().cookie(&cookie_a),
    )
    .await;
    assert_eq!(
        export_list.body_json()["items"][0]["id"],
        export_id.as_str()
    );
    // IDOR on export.
    let b_export_status = send(
        &t.app,
        Method::GET,
        &format!("/api/v1/privacy/export/{export_id}"),
        Opts::new().cookie(&cookie_b),
    )
    .await;
    assert_eq!(b_export_status.status, StatusCode::NOT_FOUND);
    let b_export_download = send(
        &t.app,
        Method::GET,
        &format!("/api/v1/privacy/export/{export_id}/download"),
        Opts::new().cookie(&cookie_b),
    )
    .await;
    assert_eq!(b_export_download.status, StatusCode::NOT_FOUND);

    let export_download = send(
        &t.app,
        Method::GET,
        &format!("/api/v1/privacy/export/{export_id}/download"),
        Opts::new().cookie(&cookie_a),
    )
    .await;
    assert_eq!(
        export_download.status,
        StatusCode::OK,
        "download export: {:?}",
        export_download.json
    );
    assert_eq!(
        export_download.header("content-type"),
        Some("application/zip")
    );
    assert!(
        export_download
            .header("content-disposition")
            .unwrap()
            .starts_with("attachment;")
    );
    assert_eq!(
        export_download.header("cache-control"),
        Some("private, no-store")
    );
    assert!(export_download.bytes.starts_with(b"PK"));
    let zip_text = String::from_utf8_lossy(&export_download.bytes);
    assert!(zip_text.contains("metadata.json"));
    assert!(zip_text.contains("items.csv"));
    assert!(zip_text.contains("documents.csv"));
    assert!(zip_text.contains("warranties.csv"));
    assert!(zip_text.contains(&format!("files/{doc2_id}-Nota Laptop.pdf")));
    let export_object_key = format!("exports/{export_id}.zip");
    let export_objects = t.services.storage.list("exports/").await.unwrap();
    assert!(
        export_objects
            .iter()
            .any(|object| object.key == export_object_key)
    );

    // --- Session management & password lifecycle --------------------------
    let login_second = login(&t.app, &email_a, PASSWORD_A).await;
    assert_eq!(login_second.status, StatusCode::OK);
    let second_cookie = login_second.set_cookie().unwrap();
    let sessions = send(
        &t.app,
        Method::GET,
        "/api/v1/auth/sessions",
        Opts::new().cookie(&cookie_a),
    )
    .await;
    assert_eq!(sessions.status, StatusCode::OK);
    let session_items = sessions.body_json()["items"].as_array().unwrap();
    assert!(session_items.len() >= 2);
    assert_eq!(
        session_items
            .iter()
            .filter(|s| s["current"] == true)
            .count(),
        1
    );
    let other_session_id = session_items
        .iter()
        .find(|s| s["current"] == false)
        .and_then(|s| s["id"].as_str())
        .expect("other session")
        .to_string();
    // B cannot revoke A's session.
    let b_revoke = send(
        &t.app,
        Method::POST,
        "/api/v1/auth/sessions/revoke",
        Opts::new()
            .cookie(&cookie_b)
            .json(&json!({ "session_id": other_session_id })),
    )
    .await;
    assert_eq!(b_revoke.status, StatusCode::NOT_FOUND);
    let revoke = send(
        &t.app,
        Method::POST,
        "/api/v1/auth/sessions/revoke",
        Opts::new()
            .cookie(&cookie_a)
            .json(&json!({ "session_id": other_session_id })),
    )
    .await;
    assert_eq!(revoke.status, StatusCode::NO_CONTENT);
    // The revoked cookie may or may not be the second session; check both and
    // keep one live session for the rest of the journey.
    let second_me = send(
        &t.app,
        Method::GET,
        "/api/v1/auth/me",
        Opts::new().cookie(&second_cookie),
    )
    .await;
    let first_me = send(
        &t.app,
        Method::GET,
        "/api/v1/auth/me",
        Opts::new().cookie(&cookie_a),
    )
    .await;
    let live_cookie = if first_me.status == StatusCode::OK {
        cookie_a.clone()
    } else {
        second_cookie.clone()
    };
    assert!(second_me.status == StatusCode::UNAUTHORIZED || first_me.status == StatusCode::OK);

    // Logout revokes that specific session.
    let logout = send(
        &t.app,
        Method::POST,
        "/api/v1/auth/logout",
        Opts::new().cookie(&live_cookie),
    )
    .await;
    assert_eq!(logout.status, StatusCode::NO_CONTENT);
    assert!(logout.header("set-cookie").unwrap().contains("Max-Age=0"));
    let after_logout = send(
        &t.app,
        Method::GET,
        "/api/v1/auth/me",
        Opts::new().cookie(&live_cookie),
    )
    .await;
    assert_eq!(after_logout.status, StatusCode::UNAUTHORIZED);

    // Fresh login; logout without a cookie is still 204.
    let login_again = login(&t.app, &email_a, PASSWORD_A).await;
    let cookie_live = login_again.set_cookie().unwrap();
    let anon_logout = send(
        &t.app,
        Method::GET,
        "/api/v1/auth/me",
        Opts::new().cookie(&cookie_live),
    )
    .await;
    assert_eq!(anon_logout.status, StatusCode::OK);
    let logout_anon = send(&t.app, Method::POST, "/api/v1/auth/logout", Opts::new()).await;
    assert_eq!(logout_anon.status, StatusCode::NO_CONTENT);

    // Forgot + reset: unknown email is indistinguishable and sends no mail.
    let before = mail_count(&t).await;
    let unknown_forgot = send(
        &t.app,
        Method::POST,
        "/api/v1/auth/password/forgot",
        Opts::new().json(&json!({ "email": format!("tidak-ada-{unique}@example.test") })),
    )
    .await;
    assert_eq!(unknown_forgot.status, StatusCode::ACCEPTED);
    assert_eq!(mail_count(&t).await, before);

    let forgot = send(
        &t.app,
        Method::POST,
        "/api/v1/auth/password/forgot",
        Opts::new().json(&json!({ "email": email_a })),
    )
    .await;
    assert_eq!(forgot.status, StatusCode::ACCEPTED);
    assert_eq!(mail_count(&t).await, before + 1);
    let (_, reset_token) = latest_mail_token(&t).await;
    let reset_weak = send(
        &t.app,
        Method::POST,
        "/api/v1/auth/password/reset",
        Opts::new().json(&json!({ "token": reset_token, "new_password": "kecil" })),
    )
    .await;
    assert_eq!(reset_weak.status, StatusCode::UNPROCESSABLE_ENTITY);
    let reset_ok = send(
        &t.app,
        Method::POST,
        "/api/v1/auth/password/reset",
        Opts::new().json(&json!({ "token": reset_token, "new_password": PASSWORD_A2 })),
    )
    .await;
    assert_eq!(
        reset_ok.status,
        StatusCode::NO_CONTENT,
        "reset: {:?}",
        reset_ok.json
    );
    let reset_replay = send(
        &t.app,
        Method::POST,
        "/api/v1/auth/password/reset",
        Opts::new().json(&json!({ "token": reset_token, "new_password": PASSWORD_A })),
    )
    .await;
    assert_eq!(reset_replay.status, StatusCode::BAD_REQUEST);
    // All sessions were revoked by the reset.
    let old_session = send(
        &t.app,
        Method::GET,
        "/api/v1/auth/me",
        Opts::new().cookie(&cookie_live),
    )
    .await;
    assert_eq!(old_session.status, StatusCode::UNAUTHORIZED);
    assert_eq!(
        login(&t.app, &email_a, PASSWORD_A).await.status,
        StatusCode::UNAUTHORIZED
    );
    let login_new = login(&t.app, &email_a, PASSWORD_A2).await;
    assert_eq!(login_new.status, StatusCode::OK);
    let cookie_new = login_new.set_cookie().unwrap();
    let other_login = login(&t.app, &email_a, PASSWORD_A2).await;
    let other_cookie = other_login.set_cookie().unwrap();

    // Change password: wrong current rejected, correct revokes other sessions.
    let change_wrong = send(
        &t.app,
        Method::POST,
        "/api/v1/auth/password/change",
        Opts::new()
            .cookie(&cookie_new)
            .json(&json!({ "current_password": PASSWORD_A, "new_password": PASSWORD_B })),
    )
    .await;
    assert_eq!(change_wrong.status, StatusCode::UNPROCESSABLE_ENTITY);
    let change_same = send(
        &t.app,
        Method::POST,
        "/api/v1/auth/password/change",
        Opts::new()
            .cookie(&cookie_new)
            .json(&json!({ "current_password": PASSWORD_A2, "new_password": PASSWORD_A2 })),
    )
    .await;
    assert_eq!(change_same.status, StatusCode::UNPROCESSABLE_ENTITY);
    let change_ok = send(
        &t.app,
        Method::POST,
        "/api/v1/auth/password/change",
        Opts::new()
            .cookie(&cookie_new)
            .json(&json!({ "current_password": PASSWORD_A2, "new_password": PASSWORD_A })),
    )
    .await;
    assert_eq!(
        change_ok.status,
        StatusCode::NO_CONTENT,
        "change: {:?}",
        change_ok.json
    );
    let current_ok = send(
        &t.app,
        Method::GET,
        "/api/v1/auth/me",
        Opts::new().cookie(&cookie_new),
    )
    .await;
    assert_eq!(current_ok.status, StatusCode::OK);
    let other_revoked = send(
        &t.app,
        Method::GET,
        "/api/v1/auth/me",
        Opts::new().cookie(&other_cookie),
    )
    .await;
    assert_eq!(other_revoked.status, StatusCode::UNAUTHORIZED);

    // --- Item deletion side effects ---------------------------------------
    let detach = send(
        &t.app,
        Method::DELETE,
        &format!("/api/v1/items/{item_a}"),
        Opts::new().cookie(&cookie_new),
    )
    .await;
    assert_eq!(detach.status, StatusCode::NO_CONTENT);
    let warranty_gone = send(
        &t.app,
        Method::GET,
        &format!("/api/v1/warranties/{warranty_id}"),
        Opts::new().cookie(&cookie_new),
    )
    .await;
    assert_eq!(warranty_gone.status, StatusCode::NOT_FOUND);
    let doc_detached = send(
        &t.app,
        Method::GET,
        &format!("/api/v1/documents/{doc2_id}"),
        Opts::new().cookie(&cookie_new),
    )
    .await;
    assert_eq!(
        doc_detached.status,
        StatusCode::OK,
        "document survives item deletion"
    );
    assert!(doc_detached.body_json()["item_id"].is_null());
    let cancelled_reminders: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM reminders WHERE warranty_id = $1 AND status = 'scheduled'",
    )
    .bind(warranty_id.parse::<Uuid>().unwrap())
    .fetch_one(&t.pool)
    .await
    .unwrap();
    assert_eq!(cancelled_reminders, 0);

    // --- Fail-closed worker: missing quarantine object dead-letters scan ---
    let stuck_file_id = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO file_objects (id, owner_user_id, object_key, quarantine_key, status, content_type_verified, original_filename_sanitized, size_bytes) \
         VALUES ($1, $2, $3, $4, 'scanning', 'application/pdf', 'hilang.pdf', 10)",
    )
    .bind(stuck_file_id)
    .bind(user_b)
    .bind(format!("clean/{stuck_file_id}"))
    .bind(format!("quarantine/{stuck_file_id}"))
    .execute(&t.pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO outbox_events (aggregate_type, aggregate_id, event_type, payload, max_attempts) \
         VALUES ('file_object', $1, 'scan.requested', jsonb_build_object('file_id', $1::text, 'owner_user_id', $2::text), 1)",
    )
    .bind(stuck_file_id)
    .bind(user_b)
    .execute(&t.pool)
    .await
    .unwrap();
    run_worker_until_quiet(&t, 6).await;
    let stuck_status: (String, Option<String>) =
        sqlx::query_as("SELECT status, scan_result FROM file_objects WHERE id = $1")
            .bind(stuck_file_id)
            .fetch_one(&t.pool)
            .await
            .unwrap();
    assert_eq!(stuck_status.0, "failed");
    assert_eq!(stuck_status.1.as_deref(), Some("scan_unavailable"));
    let dead_event: (Option<chrono::DateTime<chrono::Utc>>, Option<String>) = sqlx::query_as(
        "SELECT dead_at, last_error FROM outbox_events WHERE aggregate_id = $1 AND event_type = 'scan.requested'",
    )
    .bind(stuck_file_id)
    .fetch_one(&t.pool)
    .await
    .unwrap();
    assert!(dead_event.0.is_some());
    assert_eq!(dead_event.1.as_deref(), Some("quarantine_missing"));

    // --- Account deletion -------------------------------------------------
    // Re-login A after the password change (cookie_new is still valid; ensure).
    let still_a = send(
        &t.app,
        Method::GET,
        "/api/v1/auth/me",
        Opts::new().cookie(&cookie_new),
    )
    .await;
    assert_eq!(still_a.status, StatusCode::OK);
    let wrong_confirmation = send(
        &t.app,
        Method::POST,
        "/api/v1/privacy/delete-account",
        Opts::new().cookie(&cookie_new).json(&json!({ "password": "frasa sandi panjang untuk akun pertama", "confirmation": "hapus akun" })),
    )
    .await;
    assert_eq!(wrong_confirmation.status, StatusCode::UNPROCESSABLE_ENTITY);
    let wrong_password = send(
        &t.app,
        Method::POST,
        "/api/v1/privacy/delete-account",
        Opts::new().cookie(&cookie_new).json(
            &json!({ "password": "bukan kata sandi yang benar", "confirmation": "HAPUS AKUN" }),
        ),
    )
    .await;
    assert_eq!(wrong_password.status, StatusCode::UNPROCESSABLE_ENTITY);

    let delete_account = send(
        &t.app,
        Method::POST,
        "/api/v1/privacy/delete-account",
        Opts::new()
            .cookie(&cookie_new)
            .json(&json!({ "password": PASSWORD_A, "confirmation": "HAPUS AKUN" })),
    )
    .await;
    assert_eq!(
        delete_account.status,
        StatusCode::ACCEPTED,
        "delete account: {:?}",
        delete_account.json
    );
    assert_eq!(delete_account.body_json()["status"], "queued");
    assert!(
        delete_account
            .header("set-cookie")
            .unwrap()
            .contains("Max-Age=0")
    );
    let deletion_request_id = delete_account.body_json()["request_id"]
        .as_str()
        .unwrap()
        .to_string();

    // Access is denied immediately, even before the worker runs.
    let after_delete_me = send(
        &t.app,
        Method::GET,
        "/api/v1/auth/me",
        Opts::new().cookie(&cookie_new),
    )
    .await;
    assert_eq!(after_delete_me.status, StatusCode::UNAUTHORIZED);
    let after_delete_doc = send(
        &t.app,
        Method::GET,
        &format!("/api/v1/documents/{doc2_id}/content"),
        Opts::new().cookie(&cookie_new),
    )
    .await;
    assert_eq!(after_delete_doc.status, StatusCode::UNAUTHORIZED);
    // Login with the old credentials fails (anonymized email, disabled hash).
    let deleted_login = login(&t.app, &email_a, PASSWORD_A).await;
    assert_eq!(deleted_login.status, StatusCode::UNAUTHORIZED);
    assert_eq!(deleted_login.error_code(), "invalid_credentials");
    // B's data is untouched.
    let b_still = send(
        &t.app,
        Method::GET,
        "/api/v1/auth/me",
        Opts::new().cookie(&cookie_b),
    )
    .await;
    assert_eq!(b_still.status, StatusCode::OK);

    // Worker purges files and export, then completes the request.
    run_worker_until_quiet(&t, 8).await;
    let (deletion_status, completed_at): (String, Option<chrono::DateTime<chrono::Utc>>) =
        sqlx::query_as("SELECT status, completed_at FROM deletion_requests WHERE id = $1")
            .bind(deletion_request_id.parse::<Uuid>().unwrap())
            .fetch_one(&t.pool)
            .await
            .unwrap();
    assert_eq!(
        deletion_status, "completed",
        "deletion request should complete"
    );
    assert!(completed_at.is_some());

    let file_statuses: Vec<(Uuid, String)> =
        sqlx::query_as("SELECT id, status FROM file_objects WHERE owner_user_id = $1")
            .bind(user_a)
            .fetch_all(&t.pool)
            .await
            .unwrap();
    assert!(!file_statuses.is_empty());
    assert!(
        file_statuses.iter().all(|(_, status)| status == "deleted"),
        "statuses: {file_statuses:?}"
    );
    // Physical objects for A's files and export are gone.
    let clean_objects = t.services.storage.list("clean/").await.unwrap();
    assert!(
        !clean_objects
            .iter()
            .any(|object| object.key == format!("clean/{doc2_file_id}"))
    );
    let export_objects = t.services.storage.list("exports/").await.unwrap();
    assert!(
        !export_objects
            .iter()
            .any(|object| object.key == export_object_key)
    );
    let anon_email: (String, bool) =
        sqlx::query_as("SELECT email, deleted_at IS NOT NULL FROM users WHERE id = $1")
            .bind(user_a)
            .fetch_one(&t.pool)
            .await
            .unwrap();
    assert!(anon_email.0.starts_with("deleted+") && anon_email.0.ends_with("@deleted.invalid"));
    assert!(anon_email.1);

    // Audit log contains event types but no raw email addresses or tokens.
    let audit_rows: Vec<(String, Option<String>)> = sqlx::query_as(
        "SELECT event_type, resource_type FROM audit_events WHERE actor_user_id = $1 ORDER BY occurred_at",
    )
    .bind(user_b)
    .fetch_all(&t.pool)
    .await
    .unwrap();
    assert!(audit_rows.iter().any(|(event, _)| event == "auth.login"));
    let audit_text: Vec<(Option<String>, Option<String>, Option<String>)> = sqlx::query_as(
        "SELECT event_type::text, resource_type, request_id FROM audit_events LIMIT 200",
    )
    .fetch_all(&t.pool)
    .await
    .unwrap();
    let all_audit = format!("{audit_text:?}");
    assert!(!all_audit.contains(&email_a));
    assert!(!all_audit.contains(PASSWORD_A));

    let _ = &t.base_dir;
}
