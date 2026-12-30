<script lang="ts">
  import Icon from '#lib/components/Icon.svelte';

  let { data } = $props();

  const steps = [
    {
      n: '01',
      title: 'Catat barang',
      body: 'Beri nama, tanggal beli, harga, dan toko. Cukup yang Anda perlukan untuk menemukan kembali bukti kepemilikan.',
      icon: 'box' as const
    },
    {
      n: '02',
      title: 'Unggah bukti',
      body: 'Simpan nota, kartu garansi, atau manual dalam format PDF, JPEG, atau PNG. Setiap berkas diperiksa dulu sebelum bisa diunduh.',
      icon: 'upload' as const
    },
    {
      n: '03',
      title: 'Pantau garansi',
      body: 'Status dihitung dari tanggal berakhir. Pengingat di aplikasi muncul 30, 14, dan 7 hari sebelum masa garansi habis.',
      icon: 'shield-check' as const
    }
  ];

  const safety = [
    {
      title: 'Berkas harus lolos pemindaian',
      body: 'Unggahan masuk area karantina. Selama atau setelah gagal diperiksa, berkas tidak pernah bisa diunduh.',
      icon: 'scan' as const
    },
    {
      title: 'Tidak ada tautan publik',
      body: 'Unduhan selalu melewati pemeriksaan sesi dan kepemilikan. Objek disimpan dengan kunci acak, bukan nama asli berkas.',
      icon: 'lock' as const
    },
    {
      title: 'Akun hanya bisa melihat miliknya',
      body: 'Setiap barang, dokumen, garansi, dan pengingat dibatasi ke pemiliknya. Upaya mengakses data akun lain dijawab seolah data itu tidak ada.',
      icon: 'user' as const
    },
    {
      title: 'Kendali data ada di tangan Anda',
      body: 'Unduh arsip ZIP berisi metadata dan berkas, atau hapus akun. Ekspor dan penghapusan meminta kata sandi ulang.',
      icon: 'archive' as const
    }
  ];
</script>

<svelte:head>
  <title>KeepSafe — Arsip pribadi untuk nota dan garansi</title>
  <meta
    name="description"
    content="KeepSafe merapikan nota, kartu garansi, dan manual barang dalam satu arsip pribadi yang memeriksa keamanan berkas dan mengingatkan masa garansi."
  />
</svelte:head>

<!-- Hero -->
<section class="relative overflow-hidden">
  <div class="mx-auto grid w-full max-w-6xl gap-12 px-4 pb-16 pt-12 sm:px-6 lg:grid-cols-[1.08fr_0.92fr] lg:items-center lg:pb-24 lg:pt-20">
    <div>
      <p class="eyebrow">Arsip pribadi untuk barang Anda</p>
      <h1 class="mt-4 max-w-xl text-balance text-[2.1rem] leading-[1.06] sm:text-5xl lg:text-[3.6rem]">
        Bukti kepemilikan yang rapi, <span class="italic text-brand">sebelum</span> Anda membutuhkannya.
      </h1>
      <p class="mt-5 max-w-xl text-pretty text-[1.05rem] leading-relaxed text-ink-soft">
        Nota sering tercecer di laci atau tenggelam di galeri foto. KeepSafe menghubungkan
        bukti pembelian, kartu garansi, dan manual ke barang yang Anda miliki — lalu mengingatkan
        kapan masa garantinya mendekati akhir.
      </p>
      <div class="mt-8 flex flex-col gap-3 sm:flex-row">
        {#if data.canRegister}
          <a href="/register" class="btn btn-primary px-6">
            Mulai simpan <Icon name="arrow-right" size={17} />
          </a>
          <a href="/login" class="btn btn-secondary px-6">Sudah punya akun? Masuk</a>
        {:else}
          <a href="/login" class="btn btn-primary px-6">
            Masuk <Icon name="arrow-right" size={17} />
          </a>
        {/if}
      </div>
      <ul class="mt-8 grid gap-2 text-sm text-ink-soft">
        <li class="flex items-start gap-2">
          <Icon name="check" size={17} class="mt-0.5 shrink-0 text-brand" strokeWidth={2.2} />
          Berkas dipindai malware sebelum bisa diunduh
        </li>
        <li class="flex items-start gap-2">
          <Icon name="check" size={17} class="mt-0.5 shrink-0 text-brand" strokeWidth={2.2} />
          Tanpa tautan publik dan tanpa pelacak pihak ketiga
        </li>
        <li class="flex items-start gap-2">
          <Icon name="check" size={17} class="mt-0.5 shrink-0 text-brand" strokeWidth={2.2} />
          Ekspor dan hapus akun tersedia langsung dari pengaturan
        </li>
      </ul>
    </div>

    <!-- Illustrative archive card -->
    <div class="relative mx-auto w-full max-w-md" aria-label="Contoh kartu arsip KeepSafe" role="img">
      <div
        class="absolute -right-2 top-4 hidden h-[22rem] w-72 rotate-[5deg] rounded-2xl border border-line bg-muted shadow-card sm:block"
        aria-hidden="true"
      ></div>
      <div
        class="absolute -left-1 bottom-0 hidden h-[19rem] w-64 -rotate-[4deg] rounded-2xl border border-line bg-muted shadow-card sm:block"
        aria-hidden="true"
      ></div>
      <article class="relative rotate-[-1.2deg] rounded-2xl border border-line bg-card p-6 shadow-lift sm:p-7">
        <div class="flex items-start justify-between gap-4 border-b border-dashed border-line-strong pb-4">
          <div>
            <p class="font-sans text-[0.68rem] font-bold uppercase tracking-[0.16em] text-ink-faint">
              Kartu arsip · contoh
            </p>
            <h2 class="mt-1.5 text-2xl">Laptop kerja</h2>
          </div>
          <span
            class="inline-flex rotate-[2deg] items-center gap-1.5 rounded-md border-2 border-brand/50 px-2.5 py-1 text-[0.7rem] font-bold uppercase tracking-wider text-brand"
          >
            <Icon name="shield-check" size={14} strokeWidth={2.1} /> Aktif
          </span>
        </div>
        <dl class="mt-4 grid grid-cols-[auto_1fr] gap-x-5 gap-y-2.5 text-sm">
          <dt class="text-ink-faint">Dibeli</dt>
          <dd class="font-medium font-numeric">12 Maret 2026</dd>
          <dt class="text-ink-faint">Toko</dt>
          <dd class="font-medium">Toko Resmi Elektronik</dd>
          <dt class="text-ink-faint">Garansi s.d.</dt>
          <dd class="font-medium font-numeric">12 Maret 2027 · tersisa 87 hari</dd>
          <dt class="text-ink-faint">Dokumen</dt>
          <dd class="flex flex-wrap items-center gap-1.5 font-medium">
            <span class="inline-flex items-center gap-1 rounded-md border border-line bg-canvas px-2 py-0.5 text-xs">
              <Icon name="file-text" size={13} /> Nota pembelian.pdf
            </span>
            <span class="inline-flex items-center gap-1 rounded-md border border-line bg-canvas px-2 py-0.5 text-xs">
              <Icon name="file-text" size={13} /> Kartu garansi.pdf
            </span>
          </dd>
        </dl>
        <div class="rule-dashed mt-5 pt-4">
          <p class="font-sans text-[0.68rem] font-bold uppercase tracking-[0.16em] text-ink-faint">
            Pengingat terjadwal
          </p>
          <div class="mt-3 flex items-center justify-between gap-1 text-center text-[0.72rem] text-ink-soft">
            <div class="flex flex-col items-center gap-1">
              <span class="h-2.5 w-2.5 rounded-full border-2 border-amber bg-card"></span>
              <span class="font-semibold font-numeric">30 hari</span>
            </div>
            <span class="mb-4 h-px flex-1 bg-line-strong"></span>
            <div class="flex flex-col items-center gap-1">
              <span class="h-2.5 w-2.5 rounded-full border-2 border-amber bg-card"></span>
              <span class="font-semibold font-numeric">14 hari</span>
            </div>
            <span class="mb-4 h-px flex-1 bg-line-strong"></span>
            <div class="flex flex-col items-center gap-1">
              <span class="h-2.5 w-2.5 rounded-full border-2 border-amber bg-card"></span>
              <span class="font-semibold font-numeric">7 hari</span>
            </div>
            <span class="mb-4 h-px flex-1 bg-line-strong"></span>
            <div class="flex flex-col items-center gap-1">
              <span class="h-2.5 w-2.5 rounded-full bg-rust"></span>
              <span class="font-semibold font-numeric">Berakhir</span>
            </div>
          </div>
        </div>
      </article>
    </div>
  </div>
</section>

<!-- Steps -->
<section id="cara-kerja" class="scroll-mt-20 border-y border-line">
  <div class="mx-auto w-full max-w-6xl px-4 py-16 sm:px-6 lg:py-20">
    <div class="max-w-2xl">
      <p class="eyebrow">Cara kerja</p>
      <h2 class="mt-3 text-3xl sm:text-4xl">Tiga langkah, satu arsip yang bisa Anda percaya.</h2>
    </div>
    <ol class="mt-10 grid gap-5 md:grid-cols-3">
      {#each steps as step}
        <li class="card reveal relative flex flex-col p-6 hover:-translate-y-1 hover:shadow-lift">
          <div class="flex items-center justify-between">
            <span class="grid h-11 w-11 place-items-center rounded-xl bg-brand-soft text-brand">
              <Icon name={step.icon} size={21} />
            </span>
            <span class="font-display text-3xl italic text-ink-faint">{step.n}</span>
          </div>
          <h3 class="mt-5 text-xl">{step.title}</h3>
          <p class="mt-2 text-[0.94rem] leading-relaxed text-ink-soft">{step.body}</p>
        </li>
      {/each}
    </ol>
  </div>
</section>

<!-- What to store / what not to store -->
<section class="mx-auto w-full max-w-6xl px-4 py-16 sm:px-6 lg:py-20">
  <div class="grid gap-8 lg:grid-cols-2">
    <div>
      <p class="eyebrow">Untuk apa</p>
      <h2 class="mt-3 text-3xl sm:text-4xl">Tempat yang tepat untuk dokumen yang aman diarsipkan.</h2>
      <p class="mt-4 max-w-lg text-ink-soft">
        Fokus KeepSafe adalah barang konsumen sehari-hari. Semua berkas yang Anda unggah harus
        berupa PDF, JPEG, atau PNG dengan ukuran maksimal 15 MiB per berkas.
      </p>
      <ul class="mt-6 grid gap-3 sm:grid-cols-2">
        <li class="card-flat flex items-start gap-3 p-4">
          <Icon name="file-text" size={19} class="mt-0.5 shrink-0 text-amber" />
          <div>
            <p class="font-semibold">Nota &amp; faktur</p>
            <p class="text-sm text-ink-soft">Bukti pembelian elektronik atau hasil pindai.</p>
          </div>
        </li>
        <li class="card-flat flex items-start gap-3 p-4">
          <Icon name="shield-check" size={19} class="mt-0.5 shrink-0 text-amber" />
          <div>
            <p class="font-semibold">Kartu garansi</p>
            <p class="text-sm text-ink-soft">Garansi toko maupun pabrikan.</p>
          </div>
        </li>
        <li class="card-flat flex items-start gap-3 p-4">
          <Icon name="archive" size={19} class="mt-0.5 shrink-0 text-amber" />
          <div>
            <p class="font-semibold">Buku manual</p>
            <p class="text-sm text-ink-soft">Panduan yang sering hilang saat dibutuhkan.</p>
          </div>
        </li>
        <li class="card-flat flex items-start gap-3 p-4">
          <Icon name="lock" size={19} class="mt-0.5 shrink-0 text-amber" />
          <div>
            <p class="font-semibold">Dokumen aman lain</p>
            <p class="text-sm text-ink-soft">Berkas pendukung barang yang tidak sensitif.</p>
          </div>
        </li>
      </ul>
    </div>

    <aside class="card border-amber/40 bg-amber-soft/60 p-6 sm:p-7" aria-labelledby="batas-unggah">
      <div class="flex items-center gap-2 text-amber">
        <Icon name="alert-triangle" size={20} />
        <h2 id="batas-unggah" class="font-sans text-sm font-bold uppercase tracking-[0.12em]">
          Jangan unggah dokumen sensitif
        </h2>
      </div>
      <p class="mt-3 leading-relaxed text-amber-strong">
        KeepSafe <strong>tidak ditujukan</strong> untuk identitas resmi, data kesehatan,
        data keuangan rahasia, atau dokumen anak. Mohon jangan mengunggah:
      </p>
      <ul class="mt-3 grid gap-1.5 text-[0.93rem] text-amber-strong">
        <li>• KTP, SIM, paspor, atau kartu identitas lain</li>
        <li>• Rekening koran, kartu kredit, atau laporan pajak</li>
        <li>• Rekam medis, resep, atau hasil laboratorium</li>
        <li>• Akta, dokumen anak, atau berkas hukum berisiko tinggi</li>
      </ul>
      <p class="mt-4 text-sm leading-relaxed text-amber-strong">
        Simpan juga salinan independen dokumen penting Anda. KeepSafe adalah arsip pendamping,
        bukan satu-satunya tempat penyimpanan permanen.
      </p>
    </aside>
  </div>
</section>

<!-- Security -->
<section id="keamanan" class="scroll-mt-20 border-y border-line">
  <div class="mx-auto w-full max-w-6xl px-4 py-16 sm:px-6 lg:py-20">
    <div class="max-w-2xl">
      <p class="eyebrow">Keamanan &amp; privasi</p>
      <h2 class="mt-3 text-3xl sm:text-4xl">
        Dirancang untuk melindungi berkas Anda — dan jujur tentang batasnya.
      </h2>
      <p class="mt-4 max-w-xl leading-relaxed text-ink-soft">
        Keamanan bukan sekadar gembok di halaman depan. Berikut kontrol yang benar-benar
        diterapkan pada alur KeepSafe.
      </p>
    </div>
    <div class="mt-10 grid gap-4 sm:grid-cols-2">
      {#each safety as item}
        <div class="card reveal p-5 hover:-translate-y-1 hover:shadow-lift">
          <div class="flex items-center gap-2.5">
            <span class="grid h-8 w-8 place-items-center rounded-lg bg-brand-soft text-brand">
              <Icon name={item.icon} size={17} />
            </span>
            <h3 class="font-sans text-[1rem] font-semibold">{item.title}</h3>
          </div>
          <p class="mt-2.5 text-sm leading-relaxed text-ink-soft">{item.body}</p>
        </div>
      {/each}
    </div>
    <div class="mt-8 grid gap-3 rounded-xl border border-line bg-muted p-5 text-sm leading-relaxed text-ink-soft sm:grid-cols-2">
      <p class="flex items-start gap-2">
        <Icon name="info" size={17} class="mt-0.5 shrink-0 text-amber" />
        <span>
          Pengingat garansi hanya muncul di kotak masuk aplikasi. Kami tidak menjanjikan
          notifikasi yang terkirim atau terbaca saat Anda sedang offline.
        </span>
      </p>
      <p class="flex items-start gap-2">
        <Icon name="info" size={17} class="mt-0.5 shrink-0 text-amber" />
        <span>
          KeepSafe tidak mengenkripsi data secara end-to-end dan tidak menjanjikan ketersediaan
          tanpa gangguan. Baca <a class="link" href="/legal/privacy">Kebijakan Privasi</a>
          untuk rincian.
        </span>
      </p>
    </div>
  </div>
</section>

<!-- Pick up where you left off / reminder note -->
<section class="mx-auto w-full max-w-6xl px-4 py-14 sm:px-6">
  <div class="card flex flex-col items-start justify-between gap-6 p-6 sm:p-8 lg:flex-row lg:items-center">
    <div>
      <p class="eyebrow">Mulai sekarang</p>
      <h2 class="mt-2 text-2xl sm:text-3xl">Satu barang, satu nota pertama.</h2>
      <p class="mt-2 max-w-xl text-ink-soft">
        Tidak perlu menyiapkan semuanya sekaligus. Mulailah dari barang yang garansinya paling
        dekat berakhir.
      </p>
    </div>
    <div class="flex flex-col gap-2.5 sm:flex-row">
      <a href={data.canRegister ? '/register' : '/login'} class="btn btn-primary px-6">
        {data.canRegister ? 'Buat akun' : 'Masuk'}
      </a>
      <a href="/legal/privacy" class="btn btn-secondary px-6">Baca kebijakan privasi</a>
    </div>
  </div>
</section>
