<script lang="ts">
  import Icon from '#lib/components/Icon.svelte';
</script>

<svelte:head>
  <title>Ketentuan Penggunaan — KeepSafe</title>
  <meta
    name="description"
    content="Ketentuan Penggunaan KeepSafe: penggunaan yang diizinkan, larangan unggahan, batasan layanan, dan tanggung jawab pengguna."
  />
</svelte:head>

<article class="mx-auto w-full max-w-3xl px-4 py-12 sm:px-6 lg:py-16">
  <header>
    <p class="eyebrow">Legal</p>
    <h1 class="mt-3 text-4xl sm:text-5xl">Ketentuan Penggunaan</h1>
    <p class="mt-3 text-sm text-ink-faint">
      Versi <span class="font-semibold">1.0-draf-beta</span> · Berlaku sejak 17 Desember 2026 · Draf
      pratinjau, belum ditinjau penasihat hukum
    </p>
    <div class="alert alert-warn mt-6 flex items-start gap-2.5">
      <Icon name="alert-triangle" size={18} class="mt-0.5 shrink-0" />
      <p>
        Dokumen ini adalah draf beta. Ketentuan yang mengikat secara hukum akan ditetapkan
        penyelenggara bersama penasihat hukum sebelum pendaftaran publik dibuka.
      </p>
    </div>
  </header>

  <div class="prose-legal mt-8">
    <h2>1. Penerimaan ketentuan</h2>
    <p>
      Dengan membuat akun atau menggunakan KeepSafe, Anda menyatakan telah membaca dan
      menyetujui Ketentuan Penggunaan ini serta Kebijakan Privasi. Jika Anda tidak setuju,
      jangan gunakan layanan.
    </p>

    <h2>2. Kelayakan akun</h2>
    <ul>
      <li>Anda harus berusia minimal 18 tahun atau memiliki kapasitas hukum untuk menyetujui ketentuan ini.</li>
      <li>Informasi yang Anda berikan saat pendaftaran harus akurat dan milik Anda sendiri.</li>
      <li>Anda bertanggung jawab menjaga kerahasiaan kata sandi dan semua aktivitas pada akun Anda.</li>
      <li>Satu orang tidak diperbolehkan membuat akun untuk tujuan penyalahgunaan atau menghindari pembatasan.</li>
    </ul>

    <h2>3. Penggunaan yang diizinkan</h2>
    <p>
      KeepSafe adalah arsip pribadi untuk menyimpan bukti pembelian, kartu garansi, manual, dan
      dokumen pendukung barang konsumen yang tidak sensitif. Anda hanya boleh mengunggah berkas
      yang Anda miliki atau berhak simpan.
    </p>

    <h2>4. Konten yang dilarang</h2>
    <p>Anda dilarang mengunggah, menyimpan, atau membagikan melalui KeepSafe:</p>
    <ul>
      <li>KTP, SIM, paspor, kartu identitas keluarga, atau dokumen identitas resmi lainnya;</li>
      <li>rekam medis, resep, hasil laboratorium, atau data kesehatan pribadi;</li>
      <li>rekening koran, data kartu kredit, laporan pajak, atau rahasia keuangan;</li>
      <li>dokumen anak, akta, berkas perkara, atau dokumen hukum berisiko tinggi;</li>
      <li>berkas yang mengandung malware, kode berbahaya, atau dirancang untuk merusak sistem;</li>
      <li>konten yang melanggar hak kekayaan intelektual, privasi, atau hukum yang berlaku; serta</li>
      <li>berkas yang bukan berupa PDF, JPEG, atau PNG yang valid.</li>
    </ul>
    <p>
      Kami dapat menolak, menghapus, atau membatasi akses terhadap berkas yang melanggar
      ketentuan ini, termasuk menutup akun bila diperlukan.
    </p>

    <h2>5. Batasan teknis</h2>
    <ul>
      <li>Berkas hanya menerima PDF, JPEG, dan PNG dengan ukuran maksimal 15 MiB per berkas.</li>
      <li>Terdapat kuota penyimpanan per akun dan pembatasan laju permintaan.</li>
      <li>Berkas baru dapat diunduh setelah lolos pemindaian keamanan. Berkas yang ditolak tidak dapat diakses kembali.</li>
      <li>Permintaan yang mengubah data harus berasal dari situs KeepSafe yang sah.</li>
    </ul>

    <h2>6. Ketersediaan layanan</h2>
    <p>
      Layanan disediakan “sebagaimana adanya” dan “sebagaimana tersedia” selama masa beta.
      Kami tidak menjanjikan ketersediaan tanpa gangguan, target waktu layanan (SLA), atau
      dukungan 24/7. Pemeliharaan, kegagalan vendor, atau gangguan keamanan dapat membuat
      layanan tidak tersedia sementara.
    </p>
    <p>
      <strong>Pengingat garansi</strong> hanya berupa notifikasi di dalam aplikasi dan tidak
      dijamin terkirim atau terbaca tepat waktu. Jangan mengandalkan KeepSafe sebagai
      satu-satunya pengingat untuk tenggat penting.
    </p>
    <p>
      <strong>Simpan salinan independen.</strong> KeepSafe bukan satu-satunya salinan permanen
      dokumen vital Anda. Simpan salinan nota dan kartu garansi di tempat lain yang Anda
      kendalikan.
    </p>

    <h2>7. Hak atas konten Anda</h2>
    <p>
      Anda tetap memiliki seluruh hak atas berkas dan data yang Anda unggah. Anda memberi kami
      izin terbatas untuk memproses, menyimpan, memindai, dan menampilkan konten tersebut
      semata-mata untuk menjalankan layanan sesuai Kebijakan Privasi. Kami tidak menggunakan
      konten Anda untuk iklan atau menjualnya kepada pihak ketiga.
    </p>

    <h2>8. Penghapusan akun dan penghentian</h2>
    <p>
      Anda dapat menghapus akun sendiri kapan saja melalui Pengaturan → Privasi dengan kata
      sandi ulang dan konfirmasi “HAPUS AKUN”. Penghapusan menghentikan akses segera dan
      pembersihan fisik dilanjutkan oleh worker. Kami dapat menangguhkan atau menutup akun yang
      melanggar ketentuan ini atau membahayakan layanan.
    </p>

    <h2>9. Batasan tanggung jawab</h2>
    <p>
      Sejauh diizinkan hukum yang berlaku, penyelenggara tidak bertanggung jawab atas kerugian
      tidak langsung, insidental, atau konsekuensial, termasuk kehilangan data, kehilangan
      keuntungan, atau kerugian akibat pengingat yang tidak terkirim. Tidak ada ketentuan dalam
      dokumen ini yang membatasi hak konsumen yang tidak dapat dibatasi menurut hukum.
    </p>

    <h2>10. Perubahan ketentuan</h2>
    <p>
      Perubahan material akan dicatat dengan menaikkan nomor versi dan tanggal berlaku.
      Penggunaan layanan setelah perubahan berlaku berarti Anda menyetujui versi terbaru.
    </p>

    <h2>11. Hukum yang berlaku</h2>
    <p>
      Ketentuan ini tunduk pada hukum Republik Indonesia. Sengketa akan diselesaikan terlebih
      dahulu melalui musyawarah yang itikad baik sebelum ditempuh jalur hukum yang tersedia.
    </p>

    <h2>12. Kontak</h2>
    <p>
      Pertanyaan tentang ketentuan ini: <strong>privasi@keepsafe.example</strong> (placeholder
      selama beta).
    </p>
  </div>
</article>
