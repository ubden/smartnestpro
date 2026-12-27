# Deepnest kıyasının sonucu

Ölçüm 27 Aralık 2026'da GitHub Actions'ta yapıldı ([çalıştırma](https://github.com/ubden/smartnestpro/actions/runs/52040594239)). Yöntem, Deepnest'in lehine yapılanlar ve sınırlar [README.md](README.md) içindedir.

**Özet:** Her çalıştırmada, Deepnest'in 10 dakikada bulduğu ortanca sonuca 30 saniye dolmadan ulaştık. 20 işin 17'sinde bu, Deepnest'ten en az 5 kat önceydi. Üç işte Deepnest aynı sonucu bizden önce buldu: `e-mao`, `e-shapes0` ve `w01-mutfak-dolap`. Sonraki dakikalarda bu işlerde ya hiç ya da çok az ilerledi; 120 saniyenin sonunda bizim yerleşimimiz daha az malzeme kullanıyordu. `w01` işinde ilk 10 saniyede Deepnest'in gerisindeydik.

*In English: in every run we reached Deepnest's median 10-minute result within 30 seconds; in 17 of 20 jobs at least 5 times sooner than Deepnest itself. In three jobs (`e-mao`, `e-shapes0`, `w01`) Deepnest got to that result before we did. After 120 seconds our nestings used less material in all 20 jobs. Columns: job, parts, Deepnest at 600 s (best–worst), ours at 10 s, ours at 120 s, difference at 120 s, time to reach Deepnest's result.*

| İş | Parça | Deepnest, 600 sn (en iyi–en kötü) | SmartNestPro, 10 sn | SmartNestPro, 120 sn | Fark, 120 sn | Deepnest'in sonucuna ulaşma |
|---|---|---|---|---|---|---|
| e-albano-nest-mb-given | 24 | 2.9021 (2.9021–2.9021) | 2.7625 | 2.7489 | −5.3% | 0.0 sn (Deepnest: 8.5 sn) |
| e-dagli-strip-sheet | 30 | 0.9292 (0.9191–0.9457) | 0.9102 | 0.8803 | −5.3% | 2.5 sn (Deepnest: 477 sn) |
| e-jakobs1-nest-mb-given | 25 | 3.6667 (3.6667–3.6667) | 3.5002 | 3.3336 | −9.1% | 2.8 sn (Deepnest: 61 sn) |
| e-mao-nest-mb-given | 20 | 2.1884 (2.1714–2.3401) | 1.8284 | 1.8074 | −17.4% | 5.9 sn (Deepnest: 1.5 sn) |
| e-marques-strip-sheet | 24 | 1.1058 (1.0577–1.1168) | 1.0385 | 0.9889 | −10.6% | 0.0 sn (Deepnest: 34 sn) |
| e-shapes0-strip-sheet | 43 | 2.9002 (2.9002–2.9002) | 2.4769 | 2.4033 | −17.1% | 6.2 sn (Deepnest: 0.2 sn) |
| e-shirts-strip-sheet | 99 | 2.5905 (2.5518–2.6167) | 2.4769 | 2.4502 | −5.4% | 6.2 sn (Deepnest: 240 sn) |
| e-swim-strip-sheet | 48 | 1.6807 (1.6453–1.6973) | 1.5752 | 1.5437 | −8.2% | 4.4 sn (Deepnest: 278 sn) |
| e-trousers-strip-sheet | 64 | 2.1899 (2.1494–2.3292) | 2.1269 | 2.0633 | −5.8% | 8.2 sn (Deepnest: 94 sn) |
| m01-delikli-braket | 124 | 1.1692 (1.1504–1.2648) | 1.0521 | 1.0520 | −10.0% | 0.1 sn (Deepnest: 202 sn) |
| m02-cerceve-icine-parca | 100 | 0.6760 (0.6760–0.7187) | 0.6760 | 0.6067 | −10.3% | 0.1 sn (Deepnest: 159 sn) |
| m03-flans-pul | 128 | 1.6554 (1.5654–1.6981) | 1.4620 | 1.4109 | −14.8% | 0.1 sn (Deepnest: 588 sn) |
| m05-tekrar-L | 220 | 1.1356 (1.1168–1.1356) | 0.9109 | 0.8942 | −21.3% | 0.1 sn (Deepnest: 326 sn) |
| m06-tekrar-ucgen | 260 | 1.3540 (1.3340–1.3581) | 1.0560 | 1.0560 | −22.0% | 0.1 sn (Deepnest: 576 sn) |
| m07-plazma-kalin | 76 | 1.5069 (1.4883–1.5213) | 1.3498 | 1.3183 | −12.5% | 0.0 sn (Deepnest: 374 sn) |
| m09-500-parca | 500 | 1.2531 (1.2363–1.2672) | 1.1587 | 1.1579 | −7.6% | 0.1 sn (Deepnest: 378 sn) |
| t01-gomlek | 66 | 1.0170 (1.0169–1.0436) | 0.9537 | 0.9380 | −7.8% | 2.2 sn (Deepnest: 348 sn) |
| w01-mutfak-dolap | 76 | 4.7101 (4.7101–4.7101) | 5.1186 | 4.4593 | −5.3% | 26 sn (Deepnest: 1.1 sn) |
| w02-cnc-kavisli | 56 | 2.9724 (2.9691–2.9730) | 2.6231 | 2.6039 | −12.4% | 3.3 sn (Deepnest: 71 sn) |
| w03-kasa-parca | 56 | 2.2705 (2.2705–2.2705) | 1.8354 | 1.8352 | −19.2% | 0.0 sn (Deepnest: 0.2 sn) |

- 5 tekrarın ortancası. Malzeme: kullanılan plaka alanı / bir plakanın alanı; küçük daha iyi.
- Deepnest'in 600 saniyedeki sonucuna 120 saniye içinde ulaşılan iş: **20 / 20**.
- Aynı sonuca Deepnest'ten en az 5 kat önce ulaşılan iş: **17 / 20**.
- 120 saniyede malzeme farkının ortancası: -10.1% (-22.0% ile -5.3% arası).
- Denetimden geçmeyip sayılmayan Deepnest yerleşimi: 0 / 7894.
- İşlemci: Intel(R) Xeon(R) 6975P-C (4 çekirdek); Intel(R) Xeon(R) Platinum 8370C CPU @ 2.80GHz (4 çekirdek); AMD EPYC 9V45 96-Core Processor (4 çekirdek); INTEL(R) XEON(R) PLATINUM 8573C (4 çekirdek); AMD EPYC 7763 64-Core Processor (4 çekirdek); AMD EPYC 9V74 80-Core Processor (4 çekirdek); Intel(R) Xeon(R) 6973P-C (4 çekirdek).

`e-` ile başlayan işler ESICUP'tan, ötekiler bizden.

Ham veri: [veri](veri) (iki programın her çalıştırmada bulduğu bütün sonuçlar, saniyeleriyle). Tablo oradan yeniden üretilir: `node bench/deepnest-ozet.mjs bench/veri`. Yerleşimlerin kendisi iş akışının `ozet` dosyasındadır; GitHub bu dosyaları 90 gün saklar.
