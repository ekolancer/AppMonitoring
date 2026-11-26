import { useState, useMemo } from "react";
import {
  HelpCircle, BookOpen, Globe, Shield, ShieldAlert,
  Activity, Search, Key, ChevronDown, ListCollapse, BookOpenCheck
} from "lucide-react";
import { ScrollArea } from "@/components/ui/scroll-area";
import { Input } from "@/components/ui/input";
import { cn } from "@/lib/utils";

// Glossary Data organized by topic
const GLOSSARY_DATA = {
  monitoring: {
    icon: Globe,
    titleEN: "Basic Monitoring",
    titleID: "Monitoring Dasar",
    terms: [
      {
        term: "Response Latency",
        termID: "Latency Respons",
        descEN: "The time in milliseconds for the HTTP checker to successfully query a target node. Classified in the dashboard as: Very Fast (< 150ms), Normal (150-500ms), and Slow (> 500ms).",
        descID: "Waktu dalam milidetik bagi checker HTTP untuk berhasil meminta respon dari node target. Dikelompokkan pada dashboard menjadi: Sangat Cepat (< 150ms), Normal (150-500ms), dan Lambat (> 500ms)."
      },
      {
        term: "Uptime & Downtime",
        termID: "Uptime & Downtime",
        descEN: "Uptime is the duration a target node is successfully reachable. Downtime is the duration of an active incident when a node fails HTTP check baseline tests.",
        descID: "Uptime adalah durasi node target berhasil dijangkau. Downtime adalah durasi insiden aktif saat node gagal dalam uji baseline pengecekan HTTP."
      },
      {
        term: "Active Network Scheduler",
        termID: "Scheduler Jaringan Aktif",
        descEN: "The automated background worker that executes check cycles at defined intervals (e.g. 5m, 10m). The scheduler triggers parallel HTTP and SSL handshakes.",
        descID: "Pekerja latar belakang otomatis yang mengeksekusi siklus pemeriksaan pada interval yang ditentukan (misalnya 5m, 10m). Scheduler memicu jabat tangan HTTP dan SSL secara paralel."
      },
      {
        term: "Check Baseline",
        termID: "Pemeriksaan Baseline",
        descEN: "The benchmark measurement used to compare telemetry. Spikes are flagged when current checked latency exceeds the baseline median multiplied by the threshold configuration.",
        descID: "Pengukuran benchmark yang digunakan untuk membandingkan telemetri. Lonjakan ditandai ketika latency saat ini melebihi median baseline dikalikan dengan konfigurasi ambang batas."
      },
      {
        term: "TTFB (Time to First Byte)",
        termID: "TTFB (Time to First Byte)",
        descEN: "Measures the duration from the client making an HTTP request to receiving the first byte of data from the server. A key indicator of web server responsiveness.",
        descID: "Mengukur durasi dari saat klien melakukan permintaan HTTP hingga menerima byte data pertama dari server. Indikator utama responsivitas server web."
      },
      {
        term: "DNS Resolution",
        termID: "Resolusi DNS",
        descEN: "The process of translating a domain name (e.g., example.com) into an IP address. High DNS latency delays the overall connection process.",
        descID: "Proses menerjemahkan nama domain (misalnya example.com) menjadi alamat IP. Latency DNS yang tinggi dapat memperlambat proses koneksi secara keseluruhan."
      }
    ]
  },
  http: {
    icon: BookOpenCheck,
    titleEN: "HTTP Status",
    titleID: "HTTP Status",
    terms: [
      {
        term: "2xx Success",
        termID: "2xx Sukses",
        descEN: "Indicates the server successfully processed the request (e.g., 200 OK). Standard indicator for online domains.",
        descID: "Menunjukkan server berhasil memproses permintaan (misalnya 200 OK). Indikator standar untuk domain online."
      },
      {
        term: "3xx Redirection",
        termID: "3xx Pengalihan",
        descEN: "Indicates further action is needed to fulfill the request (e.g., 301/302). Used in Appmon to trace redirect chains and analyze SEO hijacks.",
        descID: "Menunjukkan tindakan lebih lanjut diperlukan untuk menyelesaikan permintaan (misalnya 301/302). Digunakan di Appmon untuk melacak rantai pengalihan dan menganalisis pembajakan SEO."
      },
      {
        term: "403 Forbidden",
        termID: "403 Akses Dilarang",
        descEN: "Indicates the server understood the request but refuses to authorize it. Often indicates a successfully locked down sensitive directory or IP block.",
        descID: "Menunjukkan server memahami permintaan tetapi menolak untuk mengizinkannya. Seringkali menunjukkan direktori sensitif yang berhasil dikunci atau blokir IP."
      },
      {
        term: "404 Not Found",
        termID: "404 Tidak Ditemukan",
        descEN: "Indicates the server cannot find the requested resource. Indicates a broken URL or missing asset.",
        descID: "Menunjukkan server tidak dapat menemukan sumber daya yang diminta. Menunjukkan URL rusak atau aset hilang."
      },
      {
        term: "5xx Server Error",
        termID: "5xx Kesalahan Server",
        descEN: "Indicates the server failed to fulfill an apparently valid request (e.g., 500 Internal Error, 502 Bad Gateway). Standard indicator of backend application outages.",
        descID: "Menunjukkan server gagal memproses permintaan yang valid (misalnya 500 Kesalahan Internal, 502 Bad Gateway). Indikator standar dari matinya aplikasi backend."
      }
    ]
  },
  headers: {
    icon: Shield,
    titleEN: "Security Headers",
    titleID: "Header Keamanan",
    terms: [
      {
        term: "HSTS (HTTP Strict Transport Security)",
        termID: "HSTS (HTTP Strict Transport Security)",
        descEN: "Forces browsers to only communicate with the server using secure HTTPS connections, preventing SSL stripping and hijacking attacks.",
        descID: "Memaksa browser untuk hanya berkomunikasi dengan server menggunakan koneksi HTTPS yang aman, mencegah serangan SSL stripping dan pembajakan."
      },
      {
        term: "CSP (Content Security Policy)",
        termID: "CSP (Content Security Policy)",
        descEN: "Restricts resources (such as JavaScript, CSS, Images) that the browser is allowed to load for a given page, mitigating XSS and data injection attacks.",
        descID: "Membatasi sumber daya (seperti JavaScript, CSS, Gambar) yang diizinkan dimuat oleh browser untuk halaman tertentu, memitigasi serangan XSS dan injeksi data."
      },
      {
        term: "X-Frame-Options",
        termID: "X-Frame-Options",
        descEN: "Tells the browser whether your page can be rendered in a <frame>, <iframe>, or <object>, protecting users from Clickjacking exploits.",
        descID: "Memberitahu browser apakah halaman Anda dapat ditampilkan di dalam <frame>, <iframe>, atau <object>, melindungi pengguna dari eksploitasi Clickjacking."
      },
      {
        term: "X-Content-Type-Options",
        termID: "X-Content-Type-Options",
        descEN: "Prevents the browser from MIME-sniffing a response away from the declared content-type, blocking drive-by download exploits.",
        descID: "Mencegah browser melakukan MIME-sniffing respon di luar tipe konten yang dideklarasikan, memblokir eksploitasi unduhan drive-by."
      },
      {
        term: "Referrer-Policy",
        termID: "Referrer-Policy",
        descEN: "Controls how much referrer information (sent via the Referer header) is included with requests, protecting sensitive URL parameters from leaking.",
        descID: "Mengontrol seberapa banyak informasi perujuk (dikirim melalui header Referer) yang disertakan dalam permintaan, melindungi parameter URL sensitif dari kebocoran."
      }
    ]
  },
  ssl: {
    icon: Key,
    titleEN: "SSL & TLS",
    titleID: "SSL & TLS",
    terms: [
      {
        term: "SSL Certificate",
        termID: "Sertifikat SSL",
        descEN: "A digital certificate that authenticates a website's identity and enables an encrypted cryptographic connection (HTTPS). Issued by Certificate Authorities.",
        descID: "Sertifikat digital yang mengautentikasi identitas situs web dan memungkinkan koneksi kriptografi terenkripsi (HTTPS). Diterbitkan oleh Certificate Authorities."
      },
      {
        term: "TLS Version",
        termID: "Versi TLS",
        descEN: "Transport Layer Security protocols. Standard systems require TLS 1.2 or TLS 1.3 (most secure) and flag outdated versions (TLS 1.0/1.1) as vulnerabilities.",
        descID: "Protokol Transport Layer Security. Sistem standar memerlukan TLS 1.2 atau TLS 1.3 (paling aman) dan menandai versi lama (TLS 1.0/1.1) sebagai kerentanan."
      },
      {
        term: "SSL Grade",
        termID: "Skor/Grade SSL",
        descEN: "Grading from A to F based on parameters such as certificate expiry, TLS version compliance, and cryptographic cipher strength.",
        descID: "Penilaian dari A hingga F berdasarkan parameter seperti kedaluwarsa sertifikat, kepatuhan versi TLS, dan kekuatan cipher kriptografi."
      },
      {
        term: "TLS Cipher Suite",
        termID: "TLS Cipher Suite",
        descEN: "A set of cryptographic algorithms used to establish secure connections, combining key exchange, authentication, encryption, and message integrity.",
        descID: "Kumpulan algoritma kriptografi yang digunakan untuk membangun koneksi aman, menggabungkan pertukaran kunci, autentikasi, enkripsi, dan integritas pesan."
      }
    ]
  },
  sla: {
    icon: Activity,
    titleEN: "SLA & Reliability",
    titleID: "SLA & Keandalan",
    terms: [
      {
        term: "SLA Target",
        termID: "Target SLA",
        descEN: "Service Level Agreement threshold (e.g. 99.9% uptime). Represents the baseline service reliability expected for network domains.",
        descID: "Batas Service Level Agreement (misalnya 99,9% uptime). Mewakili keandalan layanan dasar yang diharapkan untuk domain jaringan."
      },
      {
        term: "MTTR (Mean Time to Resolution)",
        termID: "MTTR (Rerata Waktu Penyelesaian)",
        descEN: "The average time required to troubleshoot, fix, and restore an offline domain back to online status.",
        descID: "Waktu rata-rata yang diperlukan untuk memecahkan masalah, memperbaiki, dan memulihkan domain offline kembali ke status online."
      },
      {
        term: "MTBF (Mean Time Between Failures)",
        termID: "MTBF (Rerata Waktu Antar Kegagalan)",
        descEN: "The average elapsed time between two consecutive offline domain failures, indicating infrastructure stability.",
        descID: "Waktu rata-rata yang berlalu di antara dua kegagalan domain offline yang berurutan, menunjukkan stabilitas infrastruktur."
      },
      {
        term: "Incident Log",
        termID: "Log Insiden",
        descEN: "An active state of service disruption logged when a domain fails its baseline connectivity checks. Includes timestamp and error reason.",
        descID: "Keadaan aktif dari gangguan layanan yang dicatat saat domain gagal dalam pemeriksaan konektivitas dasarnya. Termasuk timestamp dan alasan kesalahan."
      }
    ]
  },
  security: {
    icon: ShieldAlert,
    titleEN: "Security & WebShield",
    titleID: "Keamanan & WebShield",
    terms: [
      {
        term: "WebShield Node Agent",
        termID: "Agen Node WebShield",
        descEN: "Independent background daemon deployed on monitored machines that actively scans files using YARA rules, communicating telemetry back via API keys.",
        descID: "Daemon latar belakang independen yang dideploy pada mesin yang dipantau yang secara aktif memindai file menggunakan aturan YARA, mengirimkan telemetri melalui API key."
      },
      {
        term: "YARA Rules",
        termID: "Aturan YARA",
        descEN: "Signatures used to classify malware and scan directories for malicious content or patterns (e.g., suspicious shell scripts, webshells).",
        descID: "Tanda (signature) yang digunakan untuk mengklasifikasikan malware dan memindai direktori untuk mendeteksi konten atau pola berbahaya."
      },
      {
        term: "SEO Poisoning & Content Injection",
        termID: "SEO Poisoning & Injeksi Konten",
        descEN: "WebShield audits website HTML and metadata to check for keywords associated with gambling, spam, or search engine manipulation.",
        descID: "WebShield mengaudit HTML dan metadata situs web untuk memeriksa kata kunci yang terkait dengan perjudian, spam, atau manipulasi mesin pencari."
      },
      {
        term: "Cloaking Detection",
        termID: "Deteksi Cloaking",
        descEN: "Double-pass audits comparing standard browser requests against search bot user-agents (Googlebot) to catch cloaked redirects.",
        descID: "Audit pemindaian ganda yang membandingkan permintaan browser standar dengan user-agent bot mesin pencari (Googlebot) untuk mendeteksi pengalihan tersembunyi."
      },
      {
        term: "Sensitive Path Audit",
        termID: "Audit Path Sensitif",
        descEN: "Scans for exposed configuration directories (/.git) or environment credential files (/.env) that compromise backend security.",
        descID: "Memindai direktori konfigurasi yang terekspos (/.git) atau file kredensial lingkungan (/.env) yang mengancam keamanan backend."
      }
    ]
  },
  anomaly: {
    icon: Activity,
    titleEN: "Anomaly & Alerts",
    titleID: "Anomali & Peringatan",
    terms: [
      {
        term: "Z-Score (Z - Score)",
        termID: "Z-Score (Z - Score)",
        descEN: "A statistical measure that quantifies how far current response latency deviates from the historical median using Median Absolute Deviation (MAD).",
        descID: "Pengukuran statistik yang menentukan seberapa jauh deviasi latency respons saat ini dari median riwayat menggunakan Median Absolute Deviation (MAD)."
      },
      {
        term: "MAD (Median Absolute Deviation)",
        termID: "MAD (Median Absolute Deviation)",
        descEN: "A robust statistical measure of variability used to calculate the Z-Score, making latency anomaly detection highly resilient against outliers.",
        descID: "Metrik variabilitas statistik yang kokoh untuk menghitung Z-Score, membuat deteksi anomali latency sangat tangguh terhadap pencilan (outliers)."
      },
      {
        term: "Domain Flapping",
        termID: "Domain Flapping",
        descEN: "A state where a domain repeatedly toggles between online and offline states within a short window, causing Appmon to suppress individual alerts and notify about flapping instead.",
        descID: "Kondisi di mana domain berulang kali berpindah status antara online dan offline dalam rentang waktu singkat, sehingga Appmon menyenyapkan alert individu dan mengirimkan notifikasi flapping."
      },
      {
        term: "Latency Spike",
        termID: "Lonjakan Latency",
        descEN: "A detection triggered when the current checked latency exceeds the historical median baseline multiplied by a configured threshold.",
        descID: "Deteksi yang dipicu ketika latency pengecekan saat ini melebihi baseline median riwayat yang dikalikan dengan ambang batas (multiplier) konfigurasi."
      }
    ]
  }
};

// Acronyms definitions grid
const ACRONYMS = [
  { term: "MAD", full: "Median Absolute Deviation", defEN: "Robust statistical measure of data variability.", defID: "Ukuran variabilitas data statistik yang tangguh." },
  { term: "SLA", full: "Service Level Agreement", defEN: "Agreement representing target reliability percentage.", defID: "Persetujuan yang mewakili persentase keandalan target." },
  { term: "TLS", full: "Transport Layer Security", defEN: "Cryptographic protocol that secures communications over a network.", defID: "Protokol kriptografi yang mengamankan komunikasi melalui jaringan." },
  { term: "SSL", full: "Secure Sockets Layer", defEN: "Deprecated security technology; predecessor to TLS.", defID: "Teknologi keamanan yang sudah usang; pendahulu TLS." },
  { term: "HTTP", full: "Hypertext Transfer Protocol", defEN: "Underlying protocol used by the World Wide Web.", defID: "Protokol dasar yang digunakan oleh World Wide Web." },
  { term: "HTTPS", full: "Hypertext Transfer Protocol Secure", defEN: "Encrypted version of HTTP using TLS handshakes.", defID: "Versi HTTP terenkripsi menggunakan jabat tangan TLS." },
  { term: "HSTS", full: "HTTP Strict Transport Security", defEN: "Header forcing security policy via HTTPS.", defID: "Header memaksa kebijakan keamanan melalui HTTPS." },
  { term: "CSP", full: "Content Security Policy", defEN: "Header restricting malicious scripts from executing.", defID: "Header membatasi pengeksekusian skrip berbahaya." },
  { term: "YARA", full: "Yet Another Ridiculous Acronym", defEN: "Pattern matching tool for malware classification.", defID: "Alat pencocokan pola untuk klasifikasi malware." },
  { term: "MTTR", full: "Mean Time to Resolution", defEN: "Average duration of system repair cycles.", defID: "Rerata durasi siklus perbaikan sistem." },
  { term: "MTBF", full: "Mean Time Between Failures", defEN: "Average elapsed time between outages.", defID: "Rerata waktu yang berlalu di antara pemadaman." },
  { term: "OCR", full: "Optical Character Recognition", defEN: "Image-to-text scanning used in banner reviews.", defID: "Pemindaian gambar-ke-teks yang digunakan dalam peninjauan banner." },
  { term: "JWT", full: "JSON Web Token", defEN: "Secured token used for system authorization credentials.", defID: "Token aman yang digunakan untuk kredensial otorisasi sistem." },
  { term: "API", full: "Application Programming Interface", defEN: "Software intermediary allowing application communications.", defID: "Perantara perangkat lunak yang memungkinkan komunikasi aplikasi." },
  { term: "TTFB", full: "Time to First Byte", defEN: "Time taken to receive the first byte of response data.", defID: "Waktu yang dibutuhkan untuk menerima byte pertama data respons." },
  { term: "DNS", full: "Domain Name System", defEN: "Protocol that translates human-readable domain names into IP addresses.", defID: "Protokol yang menerjemahkan nama domain yang mudah dibaca manusia menjadi alamat IP." }
];

export function HelpPage({ lang }) {
  const [activeTab, setActiveTab] = useState("monitoring");
  const [searchQuery, setSearchQuery] = useState("");
  const isID = lang === "ID";

  // Filter glossary terms based on query
  const filteredTerms = useMemo(() => {
    const query = searchQuery.trim().toLowerCase();
    if (!query) return null; // Render default tab terms when query is empty

    const matches = [];
    Object.keys(GLOSSARY_DATA).forEach((catKey) => {
      const category = GLOSSARY_DATA[catKey];
      category.terms.forEach((t) => {
        const termLabel = (isID ? t.termID : t.term).toLowerCase();
        const termDesc = (isID ? t.descID : t.descEN).toLowerCase();
        if (termLabel.includes(query) || termDesc.includes(query)) {
          matches.push({
            ...t,
            categoryTitle: isID ? category.titleID : category.titleEN,
            categoryIcon: category.icon
          });
        }
      });
    });
    return matches;
  }, [searchQuery, isID]);

  // Tab definitions
  const tabs = Object.keys(GLOSSARY_DATA).map((key) => ({
    id: key,
    label: isID ? GLOSSARY_DATA[key].titleID : GLOSSARY_DATA[key].titleEN,
    icon: GLOSSARY_DATA[key].icon
  }));

  return (
    <ScrollArea className="h-full custom-scrollbar">
      <div className="p-6 space-y-6">
        
        {/* Page Header */}
        <div className="flex flex-col md:flex-row md:items-center justify-between gap-4 border-b border-nw-border pb-6">
          <div className="flex items-center gap-4">
            <div className="w-12 h-12 rounded-sm bg-nw-primary/15 border border-nw-primary/30 flex items-center justify-center">
              <HelpCircle size={24} className="text-nw-primary" />
            </div>
            <div>
              <h1 className="text-xl font-bold text-nw-text tracking-tight uppercase">
                {isID ? "Pusat Bantuan & Glosarium" : "Help Center & Glossary"}
              </h1>
              <p className="text-xs font-semibold text-nw-text-secondary uppercase tracking-[0.2em] mt-1">
                {isID ? "Glosarium & Pusat Pengetahuan Sistem" : "Infrastructure Glossary & Knowledge Base"}
              </p>
            </div>
          </div>

          {/* Search Box */}
          <div className="relative w-full md:max-w-xs group">
            <Search size={14} className="absolute left-3.5 top-1/2 -translate-y-1/2 text-nw-text-muted pointer-events-none group-focus-within:text-nw-primary transition-colors" />
            <Input
              className="w-full h-10 rounded-sm border border-nw-border pl-10 pr-4 text-xs text-nw-text bg-nw-surface placeholder:text-nw-text-muted outline-none focus:border-nw-primary transition-all font-sans"
              placeholder={isID ? "Cari istilah glosarium..." : "Search glossary terms..."}
              value={searchQuery}
              onChange={(e) => setSearchQuery(e.target.value)}
            />
          </div>
        </div>

        {/* Content Layout Grid */}
        <div className="grid grid-cols-1 lg:grid-cols-4 gap-6 items-start">
          
          {/* Left Navigation: Topics list */}
          {!searchQuery && (
            <div className="lg:col-span-1 flex flex-col gap-1 bg-nw-surface border border-nw-border p-3.5 rounded-sm shadow-nw-sm">
              <span className="text-[9px] font-bold text-nw-text-muted uppercase tracking-widest px-3.5 pb-2 border-b border-nw-border mb-2">
                {isID ? "Kategori Topik" : "Topic Categories"}
              </span>
              {tabs.map((tab) => {
                const Icon = tab.icon;
                const active = activeTab === tab.id;
                return (
                  <button
                    key={tab.id}
                    onClick={() => setActiveTab(tab.id)}
                    className={cn(
                      "w-full flex items-center gap-3 px-3.5 py-2.5 rounded-sm font-bold text-[11px] uppercase tracking-wider text-left border border-transparent transition-all",
                      active
                        ? "bg-nw-primary/15 border-nw-primary/30 text-white font-extrabold"
                        : "text-nw-text-secondary hover:bg-white/5 hover:text-nw-text"
                    )}
                  >
                    <Icon size={14} className={active ? "text-white" : "text-nw-text-secondary"} />
                    <span className="truncate">{tab.label}</span>
                  </button>
                );
              })}
            </div>
          )}

          {/* Right Content Area */}
          <div className={cn("space-y-6", searchQuery ? "lg:col-span-4" : "lg:col-span-3")}>
            
            {/* Case: Active Search Query */}
            {searchQuery ? (
              <div className="space-y-4">
                <div className="flex items-center justify-between">
                  <h3 className="text-xs font-bold uppercase tracking-widest text-nw-text-secondary">
                    {isID ? "Hasil Pencarian Glosarium" : "Glossary Search Results"}
                  </h3>
                  <button 
                    onClick={() => setSearchQuery("")} 
                    className="text-[10px] font-extrabold text-nw-primary uppercase tracking-widest hover:underline"
                  >
                    {isID ? "Bersihkan" : "Clear Search"}
                  </button>
                </div>
                
                {filteredTerms.length === 0 ? (
                  <div className="bg-nw-surface border border-nw-border rounded-sm p-12 text-center flex flex-col items-center justify-center gap-3 shadow-nw-sm">
                    <ListCollapse size={28} className="text-nw-text-muted opacity-40" />
                    <div>
                      <p className="text-sm font-bold text-nw-text">{isID ? "Istilah tidak ditemukan" : "No results found"}</p>
                      <p className="text-xs text-nw-text-muted mt-1">
                        {isID ? "Coba kata kunci lain atau navigasikan berdasarkan kategori topik." : "Try using different keywords or explore categories."}
                      </p>
                    </div>
                  </div>
                ) : (
                  <div className="grid grid-cols-1 md:grid-cols-2 gap-4">
                    {filteredTerms.map((t, i) => {
                      const Icon = t.categoryIcon;
                      return (
                        <div 
                          key={i} 
                          className="bg-nw-surface border border-nw-border hover:border-nw-primary/40 rounded-sm p-5 shadow-nw-sm transition-all flex flex-col justify-between hover:translate-y-[-2px] duration-300"
                        >
                          <div className="space-y-3">
                            <div className="flex items-center justify-between">
                              <span className="text-[9px] font-bold text-nw-primary uppercase tracking-widest bg-nw-primary/10 border border-nw-primary/20 px-2 py-0.5 rounded-sm flex items-center gap-1.5">
                                <Icon size={9} />
                                {t.categoryTitle}
                              </span>
                            </div>
                            <h4 className="text-sm font-bold text-nw-text tracking-tight mt-1">
                              {isID ? t.termID : t.term}
                            </h4>
                            <p className="text-xs text-nw-text-secondary leading-relaxed mt-2 font-medium">
                              {isID ? t.descID : t.descEN}
                            </p>
                          </div>
                        </div>
                      );
                    })}
                  </div>
                )}
              </div>
            ) : (
              /* Case: Default Tabs Navigation */
              <div className="space-y-4">
                <div className="flex items-center gap-3 border-b border-nw-border pb-3">
                  {(() => {
                    const Icon = GLOSSARY_DATA[activeTab].icon;
                    return <Icon size={16} className="text-nw-primary" />;
                  })()}
                  <h3 className="text-xs font-bold uppercase tracking-widest text-nw-text">
                    {isID ? GLOSSARY_DATA[activeTab].titleID : GLOSSARY_DATA[activeTab].titleEN}
                  </h3>
                </div>

                <div className="grid grid-cols-1 md:grid-cols-2 gap-4">
                  {GLOSSARY_DATA[activeTab].terms.map((t, i) => (
                    <div 
                      key={i} 
                      className="bg-nw-surface border border-nw-border hover:border-nw-primary/40 rounded-sm p-5 shadow-nw-sm transition-all flex flex-col justify-between hover:translate-y-[-2px] duration-300 group"
                    >
                      <div>
                        <h4 className="text-sm font-bold text-nw-text tracking-tight group-hover:text-nw-primary transition-colors">
                          {isID ? t.termID : t.term}
                        </h4>
                        <p className="text-xs text-nw-text-secondary leading-relaxed mt-3 font-medium">
                          {isID ? t.descID : t.descEN}
                        </p>
                      </div>
                    </div>
                  ))}
                </div>
              </div>
            )}

            {/* Common Acronyms Dictionary section (Always displayed at bottom) */}
            <div className="space-y-4 pt-6 border-t border-nw-border">
              <div>
                <h3 className="text-xs font-bold uppercase tracking-widest text-nw-text">
                  {isID ? "Kamus Singkatan Telemetri" : "Telemetry Acronym Dictionary"}
                </h3>
                <p className="text-[10px] font-bold text-nw-text-muted uppercase tracking-[0.2em] mt-1">
                  {isID ? "Daftar Singkatan Umum Pada Sistem" : "Acronyms & Terms commonly used across Appmon"}
                </p>
              </div>

              <div className="bg-nw-surface border border-nw-border rounded-sm overflow-hidden shadow-nw-sm">
                <div className="max-h-[300px] overflow-y-auto custom-scrollbar">
                  <table className="w-full text-left border-collapse">
                    <thead>
                      <tr className="border-b border-nw-border bg-nw-surface-2/60">
                        <th className="px-4 py-3 text-[10px] font-bold text-nw-text uppercase tracking-wider w-24">Acronym</th>
                        <th className="px-4 py-3 text-[10px] font-bold text-nw-text uppercase tracking-wider w-64">Full Name</th>
                        <th className="px-4 py-3 text-[10px] font-bold text-nw-text uppercase tracking-wider">Definition</th>
                      </tr>
                    </thead>
                    <tbody className="divide-y divide-nw-border font-sans">
                      {ACRONYMS.map((acro, idx) => (
                        <tr key={idx} className="hover:bg-white/5 transition-colors">
                          <td className="px-4 py-3.5 text-xs font-bold text-nw-primary font-mono">{acro.term}</td>
                          <td className="px-4 py-3.5 text-xs font-semibold text-nw-text tracking-tight">{acro.full}</td>
                          <td className="px-4 py-3.5 text-xs text-nw-text-secondary leading-relaxed font-medium">
                            {isID ? acro.defID : acro.defEN}
                          </td>
                        </tr>
                      ))}
                    </tbody>
                  </table>
                </div>
              </div>
            </div>

          </div>
        </div>

      </div>
    </ScrollArea>
  );
}
