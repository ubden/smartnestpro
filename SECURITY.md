# Güvenlik / Security

Güvenlik açığını herkese açık bir kayıtla değil, [GitHub'ın özel bildirimiyle](https://github.com/ubden/smartnestpro/security/advisories/new) veya support@ubden.com adresine yaz. / Report vulnerabilities through [GitHub private reporting](https://github.com/ubden/smartnestpro/security/advisories/new) or support@ubden.com, not in a public issue.

Yalnız en son sürüm düzeltme alır. / Only the latest release receives fixes.

**Nasıl korunuyor / How it is protected**

- Çizim dosyaları ayrı bir süreçte okunur; bozuk bir dosya uygulamayı kapatmaz. / Drawings are read in a separate process.
- Post betikleri dosyaya, ağa ve saate erişemez; süreleri ve bellekleri sınırlıdır. / Post scripts have no file, network or clock access, and limited time and memory.
- Uygulama internete yalnız izinle, yalnız GitHub'a, yalnız sürüm denetimi ve güncelleme için çıkar. / The app goes online only with permission, only to GitHub, only for updates.
- İndirilen güncelleme, GitHub'ın bildirdiği SHA-256 özetiyle karşılaştırılır. Bu, indirme hatasını yakalar; yayının kendisi değiştirilmişse yakalamaz. / A downloaded update is compared with the SHA-256 digest published by GitHub. This catches a damaged download, not a tampered release.
