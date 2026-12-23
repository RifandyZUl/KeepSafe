<script lang="ts">
  import Icon from '#lib/components/Icon.svelte';
</script>

<svelte:head>
  <title>Kebijakan Privasi — KeepSafe</title>
  <meta
    name="description"
    content="Kebijakan Privasi KeepSafe: data yang diproses, tujuan, masa retensi, subprosesor, keamanan, dan hak pengguna."
  />
</svelte:head>

<article class="mx-auto w-full max-w-3xl px-4 py-12 sm:px-6 lg:py-16">
  <header>
    <p class="eyebrow">Legal</p>
    <h1 class="mt-3 text-4xl sm:text-5xl">Kebijakan Privasi</h1>
    <p class="mt-3 text-sm text-ink-faint">
      Versi <span class="font-semibold">1.0-draf-beta</span> · Berlaku sejak 17 Desember 2026 · Draf
      pratinjau, belum ditinjau penasihat hukum
    </p>
    <div class="alert alert-warn mt-6 flex items-start gap-2.5">
      <Icon name="alert-triangle" size={18} class="mt-0.5 shrink-0" />
      <p>
        Halaman ini menjelaskan cara KeepSafe memperlakukan data Anda sejujur mungkin, termasuk
        batasan yang sering disamarkan oleh layanan lain. KeepSafe tidak menggunakan enkripsi
        end-to-end, tidak menjamin ketersediaan tanpa gangguan, dan belum memiliki tim siaga
        24/7. Alamat kontak dan nama badan hukum pada draf ini masih placeholder dan wajib
        diperbarui oleh penyelenggara sebelum peluncuran publik.
      </p>
    </div>
  </header>

  <div class="prose-legal mt-8">
    <h2>1. Siapa yang mengendalikan data Anda</h2>
    <p>
      KeepSafe dikelola oleh penyelenggara layanan KeepSafe (selanjutnya “kami”). Untuk
      pertanyaan privasi, permintaan hak pengguna, atau laporan insiden, hubungi
      <strong>privasi@keepsafe.example</strong>. Karena layanan ini masih berstatus pratinjau
      beta, identitas badan hukum, alamat, dan nomor kontak resmi akan dicantumkan di sini
      sebelum pendaftaran publik dibuka. Kami tidak mengklaim status pengendali atau prosesor
      tertentu sebelum analisis faktual dilakukan.
    </p>

    <h2>2. Data apa yang kami proses</h2>
    <ul>
      <li>
        <strong>Data akun:</strong> alamat email, kata sandi yang disimpan hanya sebagai hash
        Argon2id (bukan teks asli), zona waktu pilihan, waktu verifikasi email, serta waktu
        login terakhir.
      </li>
      <li>
        <strong>Data sesi dan keamanan:</strong> hash token sesi, waktu pembuatan, terakhir
        aktif, kedaluwarsa, dan pencabutan sesi; alamat IP dipakai sementara di memori untuk
        pembatasan laju permintaan dan tidak disimpan di basis data bersama data akun.
      </li>
      <li>
        <strong>Data arsip milik Anda:</strong> nama barang, deskripsi, tanggal pembelian,
        harga, mata uang, nama toko; metadata dokumen (judul, kategori, catatan, nama berkas
        asli); data garansi (penyedia, tanggal mulai dan berakhir, keterangan); serta pengingat
        yang diturunkan darinya.
      </li>
      <li>
        <strong>Berkas dokumen:</strong> isi berkas PDF, JPEG, atau PNG yang Anda unggah, beserta
        tipe yang diverifikasi dari isi, ukuran, checksum SHA-256, dan hasil pemindaian.
      </li>
      <li>
        <strong>Log audit:</strong> jenis peristiwa (misalnya login berhasil, perubahan
        dokumen), jenis dan ID sumber daya, ID pengguna, ID permintaan, hasil, dan waktu.
        Catatan audit tidak memuat kata sandi, token mentah, atau alamat email mentah.
      </li>
    </ul>
    <p>
      Kami tidak meminta nama legal, NIK, nomor telepon, atau data pembayaran. Kami tidak
      memasang pelacak analitik pihak ketiga, iklan, atau cookie non-esensial.
    </p>

    <h2>3. Untuk tujuan apa data diproses</h2>
    <ul>
      <li>Menyediakan fungsi inti: menyimpan metadata, berkas, garansi, pengingat, dan dasbor.</li>
      <li>Mengamankan layanan: memverifikasi email, mengelola sesi, membatasi percobaan penyalahgunaan, dan mencatat peristiwa keamanan.</li>
      <li>Memindai berkas untuk memastikan tidak ada malware sebelum berkas dapat diunduh.</li>
      <li>Mengirim email transaksional (verifikasi email dan atur ulang kata sandi).</li>
      <li>Memenuhi permintaan Anda: ekspor data dan penghapusan akun.</li>
      <li>Menjaga keandalan layanan: pemulihan objek yatim dan rekonsiliasi status.</li>
    </ul>

    <h2>4. Dasar pemrosesan</h2>
    <p>
      Kami memproses data karena diperlukan untuk menyediakan layanan yang Anda minta,
      berdasarkan persetujuan saat pendaftaran, dan karena kepentingan sah untuk menjaga
      keamanan layanan. Kami tidak menjual data pribadi. Penentuan dasar hukum yang tepat
      menurut UU 27/2022 tentang Pelindungan Data Pribadi dan peraturan pelaksananya — termasuk
      PP 33/2026 yang dijadwalkan berlaku 16 Januari 2027 — perlu dikonfirmasi oleh penasihat
      hukum berdasarkan status dan lokasi penyelenggara pada saat operasional.
    </p>

    <h2>5. Berapa lama data disimpan</h2>
    <ul>
      <li>
        <strong>Data arsip dan berkas:</strong> selama akun Anda aktif. Saat Anda menghapus
        dokumen, barang, atau garansi, data langsung tidak dapat diakses melalui API; objek
        fisik dihapus oleh worker dalam hitungan menit hingga jam. Jika worker gagal, rekonsiliasi
        berkala menandai dan mengulang pembersihan.
      </li>
      <li>
        <strong>Ekspor data:</strong> arsip ZIP dan tautan unduhannya berumur pendek (default
        1 jam, dapat dikonfigurasi penyelenggara) dan dibersihkan otomatis setelah kedaluwarsa.
      </li>
      <li>
        <strong>Penghapusan akun:</strong> akses ditutup seketika; email dianonimkan menjadi
        alamat internal, kata sandi dinonaktifkan, sesi dicabut, dan berkas serta ekspor dihapus
        oleh worker. Permintaan penghapusan tercatat sampai selesai.
      </li>
      <li>
        <strong>Token verifikasi dan atur ulang:</strong> disimpan sebagai hash dan kedaluwarsa
        (verifikasi 24 jam, atur ulang 30 menit), atau tidak berlaku setelah dipakai sekali.
      </li>
      <li>
        <strong>Log audit:</strong> disimpan untuk investigasi keamanan; masa retensinya belum
        diotomatiskan pada versi beta dan akan ditetapkan dalam kebijakan retensi operasional.
      </li>
      <li>
        <strong>Cadangan (backup):</strong> jika penyelenggara mengaktifkan cadangan basis data
        atau penyimpanan objek, salinan cadangan dapat memuat data terhapus hingga siklus
        retensi cadangan berakhir. Kebijakan retensi cadangan wajib ditetapkan penyelenggara dan
        tidak menjanjikan pemulihan tanpa batas.
      </li>
    </ul>

    <h2>6. Dengan siapa data dibagikan</h2>
    <p>Kami tidak menjual atau menyewakan data Anda. Data hanya dibagikan kepada subprosesor yang diperlukan untuk mengoperasikan layanan:</p>
    <ul>
      <li><strong>Penyedia hosting dan basis data terkelola</strong> — menjalankan API, worker, dan basis data PostgreSQL.</li>
      <li><strong>Penyedia penyimpanan objek privat</strong> — menyimpan berkas terenkripsi saat istirahat (sesuai default penyedia) tanpa akses publik.</li>
      <li><strong>Penyedia pengiriman email transaksional</strong> — menerima alamat email dan isi email verifikasi atau atur ulang kata sandi.</li>
      <li><strong>Penyedia layanan pemindaian malware</strong> (jika diaktifkan) — menerima isi berkas di area karantina untuk diperiksa.</li>
      <li><strong>Otoritas berwenang</strong> — hanya jika diwajibkan hukum yang berlaku dan setelah verifikasi permintaan yang sah.</li>
    </ul>
    <p>
      Daftar nama vendor, lokasi pemrosesan, dan perjanjian pemrosesan data yang aktual
      bergantung pada konfigurasi penyelenggaraan dan wajib didokumentasikan sebelum peluncuran
      publik. Jika data dipindahkan ke luar Indonesia, penyelenggara wajib memastikan syarat
      transfer yang berlaku terpenuhi.
    </p>

    <h2>7. Cookie dan penyimpanan lokal</h2>
    <p>
      Kami hanya menggunakan dua cookie. Pertama, cookie sesi esensial: <code>HttpOnly</code>,
      <code>SameSite=Lax</code>, dan (di produksi) <code>Secure</code> dengan prefiks
      <code>__Host-</code>. Cookie ini tidak dapat dibaca JavaScript dan tidak dipakai untuk
      iklan. Kedua, cookie <code>theme</code> yang hanya menyimpan pilihan mode gelap atau
      terang, dan baru dibuat bila Anda menekan tombolnya.
      Kami tidak menggunakan cookie analitik atau pihak ketiga. Aplikasi web tidak
      menyimpan nama dokumen atau token di penyimpanan lokal browser untuk analitik.
    </p>

    <h2>8. Bagaimana kami melindungi data</h2>
    <ul>
      <li>Kata sandi di-hash dengan Argon2id dan garam unik; kebijakan minimal 15 karakter dengan daftar blokir.</li>
      <li>Token sesi, verifikasi, dan atur ulang dibuat acak dan disimpan dalam bentuk hash; token mentah hanya ada di cookie atau tautan email.</li>
      <li>Kontrol kepemilikan diterapkan di setiap kueri: data akun lain dijawab seolah tidak ada.</li>
      <li>Permintaan yang mengubah data wajib memiliki header <code>Origin</code> yang cocok; tidak ada CORS lintas situs.</li>
      <li>Berkas hanya diunggah ke area karantina, diperiksa, dan baru dapat diunduh setelah berstatus tersedia; unduhan dikirim sebagai lampiran dengan <code>nosniff</code> dan tanpa cache.</li>
      <li>Kata sandi ulang diminta untuk ekspor data dan penghapusan akun.</li>
    </ul>
    <p>
      Tidak ada sistem yang sepenuhnya bebas risiko. Kami tidak mengklaim sertifikasi keamanan
      atau kepatuhan tertentu, dan kontrol yang belum diverifikasi secara independen akan
      dicatat terbuka dalam dokumentasi rilis.
    </p>

    <h2>9. Hak Anda</h2>
    <ul>
      <li><strong>Akses dan koreksi:</strong> lihat dan perbarui metadata barang serta dokumen kapan saja di aplikasi.</li>
      <li><strong>Ekspor:</strong> minta arsip ZIP berisi metadata dan berkas melalui Pengaturan → Privasi dengan kata sandi ulang.</li>
      <li><strong>Penghapusan:</strong> hapus item atau dokumen satu per satu, atau hapus akun secara permanen melalui Pengaturan → Privasi dengan konfirmasi tertulis.</li>
      <li><strong>Keberatan atau pertanyaan:</strong> hubungi kontak privasi di atas. Kami dapat meminta verifikasi identitas yang wajar sebelum menindaklanjuti.</li>
    </ul>

    <h2>10. Anak-anak dan data berisiko tinggi</h2>
    <p>
      KeepSafe tidak ditujukan untuk anak di bawah 18 tahun. Jangan mengunggah data pribadi yang
      bersifat sensitif atau berisiko tinggi — seperti identitas resmi, data kesehatan, data
      keuangan rahasia, atau dokumen anak. Jika kami mengetahui adanya berkas semacam itu, kami
      dapat menghapusnya atau menutup akun yang bersangkutan.
    </p>

    <h2>11. Insiden keamanan</h2>
    <p>
      Jika terjadi pelanggaran data pribadi, kami akan mencatat kejadian, membatasi dampak,
      memulihkan layanan dari cadangan bila memungkinkan, dan memberi tahu pengguna terdampak
      serta pihak berwenang sesuai waktu dan syarat yang diwajibkan hukum yang berlaku.
      Pengguna dapat melaporkan dugaan kerentanan ke <strong>keamanan@keepsafe.example</strong>.
      Kami tidak menjanjikan waktu tanggap tertentu selama masa beta.
    </p>

    <h2>12. Perubahan kebijakan</h2>
    <p>
      Perubahan material akan dicatat dengan menaikkan nomor versi dan tanggal berlaku. Versi
      sebelumnya dapat disediakan atas permintaan. Penggunaan layanan setelah perubahan
      berlaku berarti Anda menyetujui versi terbaru.
    </p>

    <h2>13. Hubungi kami</h2>
    <p>
      Privasi: <strong>privasi@keepsafe.example</strong> · Keamanan:
      <strong>keamanan@keepsafe.example</strong> · Alamat email ini adalah placeholder pada
      pratinjau beta dan wajib diganti sebelum operasi publik.
    </p>
  </div>
</article>
