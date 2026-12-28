# Güvenlik / Security

Güvenlik açığını herkese açık bir kayıtla değil, [GitHub'ın özel bildirimiyle](https://github.com/ubden/smartnestpro/security/advisories/new) veya support@ubden.com adresine yaz. / Report vulnerabilities through [GitHub private reporting](https://github.com/ubden/smartnestpro/security/advisories/new) or support@ubden.com, not in a public issue.

Yalnız en son sürüm düzeltme alır. / Only the latest release receives fixes.

**Nasıl korunuyor / How it is protected**

- Çizim dosyaları ayrı bir süreçte okunur; bozuk bir dosya uygulamayı kapatmaz. / Drawings are read in a separate process.
- Post betikleri dosyaya, ağa ve saate erişemez; süreleri ve bellekleri sınırlıdır. / Post scripts have no file, network or clock access, and limited time and memory.
- Uygulama kendiliğinden yalnız izinle, yalnız GitHub'a, yalnız sürüm denetimi ve güncelleme için bağlanır. / On its own the app connects only with permission, only to GitHub, only for updates.
- Makineye, ortağa ve yazıcıya yalnız kullanıcının eklediği adresten, yalnız dosya gider; makineyi başlatan veya hareket ettiren hiçbir istek yoktur. / Machines, partners and printers receive only files, only at addresses the user added; no request starts or moves a machine.
- Parolalar işletim sisteminin kasasında durur; veritabanına, projeye ve iletilere yazılmaz. SFTP ve FTPS sunucusunun kimliği ilk bağlantıda onaylatılır, değişirse gönderim durur. / Passwords live in the operating system's vault, never in the database, project or messages. The identity of an SFTP or FTPS server is confirmed at first use; if it changes, sending stops.
- FTP ve makine denetleyicilerinin HTTP arayüzü şifresizdir; yalnız atölye ağında kullan. / FTP and the HTTP interface of machine controllers are not encrypted; use them only inside the shop network.
- İndirilen güncelleme, GitHub'ın bildirdiği SHA-256 özetiyle karşılaştırılır. Bu, indirme hatasını yakalar; yayının kendisi değiştirilmişse yakalamaz. / A downloaded update is compared with the SHA-256 digest published by GitHub. This catches a damaged download, not a tampered release.
