# Kıyas

Rakamlar yalnız açık kaynak programlarla karşılaştırılır. Ticari programların çoğunun lisansı kıyas yayımlamayı kısıtlar; onlar için bir hız iddiamız yoktur.

## Deepnest ile

Sonuç: [sonuc-deepnest.md](sonuc-deepnest.md).

Soru: *Deepnest'in 10 dakikada bulduğu yerleşim kadar iyisine SmartNestPro kaç saniyede ulaşıyor?*

| | |
|---|---|
| Programlar | Bu deponun yayımlanan motoru; [deepnest-next](https://github.com/deepnest-next/deepnest) v1.6.0-beta.1, değiştirilmemiş Linux paketi |
| Makine | Bir iş için iki program da aynı GitHub Actions makinesinde, sırayla çalışır |
| Süre | Deepnest 600 sn, SmartNestPro 120 sn |
| Tekrar | Her iş 5 kez; ortanca, en iyi ve en kötü yazılır |
| İşler | ESICUP'tan 9 iş ve bizim 11 işimiz ([jobs](jobs)). Kusurlu, artıklı ya da birden çok ölçülü plaka içeren işler Deepnest'te aynı koşulla kurulamadığı için yoktur |
| Ölçü | Kullanılan malzeme: dolu plakalar + son plakanın kullanılan yüksekliği, bir plakanın alanına bölünür. Küçük daha iyidir |
| Denetim | İki programın her yerleşimi aynı bağımsız denetimden geçer: çakışma, boşluk, kenar payı, izin verilen dönüş, adet |

Deepnest'in lehine yapılanlar:

- Ayarları varsayılan hâlindedir. Yalnız boşluk ve dönüş sayısı işe göre yazılır; çizgi birleştirme kapalıdır, çünkü burada yalnız yerleşim ölçülür.
- Parçaları sola yığdığı için iş ona çeyrek tur dönük verilir; böylece onun yığdığı yön, ölçünün saydığı yöndür.
- Yuvarlama yüzünden geçersiz sayılmasın diye boşluğa küçük bir pay (3 m'lik plakada 0,05 mm) eklenir, denetimde bu payın iki katı hoş görülür.
- Delik içine koyduğu parçaya istenen boşluğun yarısını bıraktığı için delikler ona yarım boşluk daraltılmış verilir; yoksa delikli işlerdeki yerleşimlerinin hepsi denetimden kalırdı.

Bilinen sınırlar:

- Deepnest'in başlangıç sayısı sabitlenemez; her çalıştırması farklıdır.
- Makine sanaldır ve ekran kartı yoktur. Saniyeler senin bilgisayarında farklı olur; oranlar da değişebilir.
- Deepnest plakayı değil parçaların yoğunluğunu iyileştirir. Ölçümüz atölyede önemli olanı, geriye kalan düz şeridi sayar.
- İşlerin yarısını biz seçtik ve hangi motorları kullanacağımıza da bu işlerle karar verdik.

Yinelemek için: GitHub'da **Actions → Kıyas → Run workflow**. Her çalıştırmanın ham verisi (bütün yerleşimler, saniyeleriyle) iş akışının dosyalarındadır.

## Motor seçimi (Faz 0)

[sonuc-2026-12-26.md](sonuc-2026-12-26.md): Nestbolt ile Dunnock'un 29 işteki karşılaştırması. Bu ölçüm iki motoru birlikte yarıştırma kararının nedenidir; `node bench/run.mjs` ile yinelenir.
