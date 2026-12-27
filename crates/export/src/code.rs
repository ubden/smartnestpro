//! QR, DataMatrix ve Code 128. Kodlar yalnız kimlik taşır; müşteri bilgisi yazılmaz.
use anyhow::{Result, anyhow, ensure};
use qrcodegen::{QrCode, QrCodeEcc};
use serde::{Deserialize, Serialize};

use crate::page::Page;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CodeKind {
    None,
    #[default]
    Qr,
    #[serde(rename = "code128")]
    Code128,
    #[serde(rename = "datamatrix")]
    DataMatrix,
}

/// Çizilmeye hazır kod: satır satır koyu modüller. Code 128 tek satırdır.
pub struct Matrix {
    pub columns: usize,
    pub rows: usize,
    pub dark: Vec<bool>,
}

impl Matrix {
    /// Kod okuyucunun aradığı boş kenar (modül).
    pub fn quiet(kind: CodeKind) -> f64 {
        match kind {
            CodeKind::Qr => 2.0,
            CodeKind::Code128 => 10.0,
            _ => 1.0,
        }
    }

    /// Kodu `size` ölçüsüne çizer; modüller köşeden başlar.
    pub fn draw(&self, page: &mut Page, x: f64, y: f64, size: [f64; 2]) {
        let cell = [size[0] / self.columns as f64, size[1] / self.rows as f64];
        page.modules(x, y, cell, self.rows, self.columns, |r, c| self.dark[r * self.columns + c]);
    }
}

pub fn encode(kind: CodeKind, text: &str) -> Result<Option<Matrix>> {
    Ok(match kind {
        CodeKind::None => None,
        CodeKind::Qr => Some(qr(text)?),
        CodeKind::DataMatrix => {
            let m = datamatrix::DataMatrix::encode_str(text, datamatrix::SymbolList::default().enforce_square())
                .map_err(|e| anyhow!("DataMatrix: {e:?}"))?
                .bitmap();
            let mut dark = vec![false; m.width() * m.height()];
            m.pixels().for_each(|(x, y)| dark[y * m.width() + x] = true);
            Some(Matrix { columns: m.width(), rows: m.height(), dark })
        }
        CodeKind::Code128 => {
            let mut dark = Vec::new();
            for v in code128(text)? {
                WIDTHS[v].bytes().enumerate().for_each(|(i, w)| dark.extend(vec![i % 2 == 0; usize::from(w - b'0')]));
            }
            Some(Matrix { columns: dark.len(), rows: 1, dark })
        }
    })
}

pub fn qr(text: &str) -> Result<Matrix> {
    let q = QrCode::encode_text(text, QrCodeEcc::Medium).map_err(|_| anyhow!("QR için yazı çok uzun"))?;
    let n = q.size();
    Ok(Matrix { columns: n as usize, rows: n as usize, dark: (0..n * n).map(|i| q.get_module(i % n, i / n)).collect() })
}

const START_B: usize = 104;
const START_C: usize = 105;
const TO_C: usize = 99;
const TO_B: usize = 100;
const STOP: usize = 106;

/// Sembol değerleri: başlangıç, veri, denetim, bitiş. Uzun rakam dizileri C kümesinde ikişer yazılır.
fn code128(text: &str) -> Result<Vec<usize>> {
    let b = text.as_bytes();
    ensure!(!b.is_empty() && b.len() <= 80 && b.iter().all(|c| (32..127).contains(c)), "Code 128 yalnız İngilizce harf, rakam ve işaret taşır (en çok 80)");
    let digits = |i: usize| b[i..].iter().take_while(|c| c.is_ascii_digit()).count();
    let mut i = 0;
    let mut pairs = digits(0) >= 4 || (b.len() == 2 && digits(0) == 2);
    let mut out = vec![if pairs { START_C } else { START_B }];
    while i < b.len() {
        let run = digits(i);
        if pairs {
            if run >= 2 {
                out.push(usize::from(b[i] - b'0') * 10 + usize::from(b[i + 1] - b'0'));
                i += 2;
            } else {
                out.push(TO_B);
                pairs = false;
            }
        } else if run % 2 == 0 && (run >= 6 || (run >= 4 && i + run == b.len())) {
            out.push(TO_C);
            pairs = true;
        } else {
            out.push(usize::from(b[i] - 32));
            i += 1;
        }
    }
    let check = out.iter().enumerate().map(|(i, v)| i.max(1) * v).sum::<usize>() % 103;
    out.extend([check, STOP]);
    Ok(out)
}

/// Sembol değerine göre çubuk ve boşluk genişlikleri (ISO/IEC 15417).
const WIDTHS: [&str; 107] = [
    "212222", "222122", "222221", "121223", "121322", "131222", "122213", "122312", "132212", "221213", "221312", "231212", "112232", "122132", "122231",
    "113222", "123122", "123221", "223211", "221132", "221231", "213212", "223112", "312131", "311222", "321122", "321221", "312212", "322112", "322211",
    "212123", "212321", "232121", "111323", "131123", "131321", "112313", "132113", "132311", "211313", "231113", "231311", "112133", "112331", "132131",
    "113123", "113321", "133121", "313121", "211331", "231131", "213113", "213311", "213131", "311123", "311321", "331121", "312113", "312311", "332111",
    "314111", "221411", "431111", "111224", "111422", "121124", "121421", "141122", "141221", "112214", "112412", "122114", "122411", "142112", "142211",
    "241211", "221114", "413111", "241112", "134111", "111242", "121142", "121241", "114212", "124112", "124211", "411212", "421112", "421211", "212141",
    "214121", "412121", "111143", "111341", "131141", "114113", "114311", "411113", "411311", "113141", "114131", "311141", "411131", "211412", "211214",
    "211232", "2331112",
];
