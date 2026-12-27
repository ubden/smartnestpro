# Dunnock 2.0.0

- Kaynak: https://github.com/Polhem-AB/dunnock · Apache-2.0 (`LICENSE`, `NOTICE`); içindeki Clipper2 BSL-1.0 (`LICENSE.clipper2`)
- `windows-x64/dunnock.dll`: PyPI'daki resmî `dunnock-2.0.0` Windows tekerleğinden alındı, değiştirilmedi.
  SHA-256 `2dee0171e95ee8785646d02d0cb32a33036bfb0bce0e45631d35485a24be6753` (tekerleğin kendi `RECORD` dosyasıyla aynı)
- Yalnız `KERNEL32.dll` ve `msvcrt.dll` kullanır.
- macOS ve Linux kitaplıkları depoda durmaz: `node tools/paket/motor.mjs dunnock` aynı sürümün resmî tekerleğini indirir ve
  özetini sabit değerle karşılaştırır. Kitaplık yoksa uygulama yalnız Nestbolt ile çalışır.
