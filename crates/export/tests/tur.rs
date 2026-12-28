//! Kapı ölçütü: çıktı geri okununca özgün eğriden en çok 0,01 mm ayrılır (iki yönde).
use std::{collections::HashMap, path::Path as FsPath};

use snp_export::{Item, Layers, Options, SheetOut, dxf, page, report, svg};
use snp_geom::{Affine, Contour, Path, Point, RigidTransform, Segment, bounds, dist, parts::Shape};
use snp_import::{Built, Op, Raw, Settings, build, guess, read};

const LIMIT: f64 = 0.01;

/// Eğrilerin sık noktaları ve aralarındaki doğru parçaları.
struct Lines {
    segments: Vec<[Point; 2]>,
    grid: HashMap<(i64, i64), Vec<usize>>,
}

const CELL: f64 = 2.0;

fn cell(p: Point) -> (i64, i64) {
    ((p[0] / CELL).floor() as i64, (p[1] / CELL).floor() as i64)
}

impl Lines {
    fn new(curves: &[(Contour, bool)]) -> Self {
        let mut segments = vec![];
        for (c, closed) in curves {
            let mut points = Path::new(0, c.clone(), false).flatten(0.0005);
            if *closed && dist(points[0], *points.last().unwrap()) > 1e-9 {
                points.push(points[0]);
            }
            for w in points.windows(2) {
                let n = (dist(w[0], w[1]) / 1.0).ceil().max(1.0) as usize;
                let at = |i: usize| [0, 1].map(|k| w[0][k] + (w[1][k] - w[0][k]) * i as f64 / n as f64);
                segments.extend((0..n).map(|i| [at(i), at(i + 1)]));
            }
        }
        let mut grid: HashMap<_, Vec<usize>> = HashMap::new();
        for (i, s) in segments.iter().enumerate() {
            let mut keys = s.map(cell).to_vec();
            keys.dedup();
            keys.into_iter().for_each(|k| grid.entry(k).or_default().push(i));
        }
        Self { segments, grid }
    }

    fn distance(&self, p: Point) -> f64 {
        let (x, y) = cell(p);
        (-1..=1)
            .flat_map(|i| (-1..=1).map(move |j| (x + i, y + j)))
            .filter_map(|k| self.grid.get(&k))
            .flatten()
            .map(|i| snp_geom::segment_distance(p, self.segments[*i][0], self.segments[*i][1]))
            .fold(f64::INFINITY, f64::min)
    }

    /// Bu çizgilerin her noktasından diğerine en büyük uzaklık.
    fn worst(&self, other: &Lines) -> f64 {
        self.segments.iter().flat_map(|s| s.iter().map(|p| other.distance(*p))).fold(0.0, f64::max)
    }
}

/// `up`: SVG okuyucusu y'yi yalnız çevirir; plaka yüksekliği kadar kayar.
fn compare(what: &str, wanted: &Lines, raw: &Raw, up: f64) {
    let got: Vec<_> = raw
        .paths
        .iter()
        .filter(|p| raw.styles[p.style].layer != "SHEET" && raw.styles[p.style].color != "#808080")
        .map(|p| (p.transformed(&Affine { m: [[raw.unit.mm, 0.0], [0.0, raw.unit.mm]], t: [0.0, up] }).curve, p.closed))
        .collect();
    let got = Lines::new(&got);
    assert!(!wanted.segments.is_empty() && !got.segments.is_empty(), "{what}: boş");
    let (a, b) = (wanted.worst(&got), got.worst(wanted));
    println!("{what}: eksik {a:.5} mm, fazla {b:.5} mm");
    assert!(a < LIMIT && b < LIMIT, "{what}: {a} / {b}");
}

/// Parçaları yan yana, her birini başka açıyla (biri aynalı) dizer.
fn arrange<'a>(built: &'a Built, raw: &'a Raw, ops: &'a [Op]) -> SheetOut<'a> {
    let mut x = 10.0;
    let mut high = 0.0f64;
    let mut items = vec![];
    for (i, p) in built.parts.iter().enumerate() {
        let mut at = RigidTransform { translation: [0.0, 0.0], rotation_radians: 0.37 * (i + 1) as f64, mirrored: i % 2 == 1 };
        let b = bounds(p.shape.outer.transformed(&Affine::placement(&at)).flatten(0.01));
        at.translation = [x - b[0], 10.0 - b[1]];
        x += b[2] - b[0] + 5.0;
        high = high.max(b[3] - b[1]);
        items.push(Item { name: "p", shape: &p.shape, styles: &raw.styles, ops, at, row: i, bands: [false; 4] });
    }
    SheetOut { name: "1".into(), width: x + 5.0, height: high + 20.0, items, ..Default::default() }
}

fn wanted(sheet: &SheetOut) -> Lines {
    let curves: Vec<_> = sheet
        .items
        .iter()
        .flat_map(|i| {
            let place = Affine::placement(&i.at);
            i.shape.paths().flat_map(Path::cut_pieces).map(move |(c, closed)| (c.transformed(&place), closed)).collect::<Vec<_>>()
        })
        .collect();
    Lines::new(&curves)
}

fn round_trip(name: &str, bytes: &[u8]) {
    let raw = read(name, bytes).unwrap();
    let ops = guess(&raw, raw.unit.mm);
    let built = build(&raw, &Settings { scale: raw.unit.mm, ops: ops.clone(), chain: Default::default() });
    let sheet = arrange(&built, &raw, &ops);
    let lines = wanted(&sheet);
    let sheets = [sheet];
    let o = Options::default();
    let out = dxf(&sheets, &o).unwrap();
    if let Ok(dir) = std::env::var("SNP_CIKTI") {
        let stem = FsPath::new(name).file_stem().unwrap().to_string_lossy().replace(' ', "_");
        std::fs::write(FsPath::new(&dir).join(format!("{stem}.dxf")), &out).unwrap();
        std::fs::write(FsPath::new(&dir).join(format!("{stem}.svg")), svg(&sheets[0], &o)).unwrap();
        std::fs::write(FsPath::new(&dir).join(format!("{stem}.pdf")), page::pdf(&[report::full_size(&sheets[0])], &stem, snp_export::frame::Lang::Tr).unwrap())
            .unwrap();
    }
    compare(&format!("{name} dxf"), &lines, &read("a.dxf", &out).unwrap(), 0.0);
    let flat = dxf(&sheets, &Options { polyline: Some(0.005), ..o.clone() }).unwrap();
    compare(&format!("{name} dxf çoklu çizgi"), &lines, &read("a.dxf", &flat).unwrap(), 0.0);
    let old = dxf(&sheets, &Options { r12: true, ..o.clone() }).unwrap();
    assert!(old.is_ascii());
    compare(&format!("{name} dxf R12"), &lines, &read("a.dxf", &old).unwrap(), 0.0);
    compare(&format!("{name} svg"), &lines, &read("a.svg", svg(&sheets[0], &o).as_bytes()).unwrap(), sheets[0].height);
}

/// Her eğri türü: çember, eksik çember, elips, elips yayı, küp ve kare Bézier, düz/yay karışık.
#[test]
fn her_egri_turu_ayni_doner() {
    let svg = r#"<svg xmlns="http://www.w3.org/2000/svg" width="400mm" height="300mm" viewBox="0 0 400 300">
      <g fill="none" stroke="red">
      <circle cx="40" cy="40" r="30"/><circle cx="40" cy="40" r="4"/>
      <ellipse cx="130" cy="40" rx="45" ry="20"/><ellipse cx="130" cy="40" rx="5" ry="12"/>
      <path d="M200 20h60a20 20 0 0 1 0 40h-60z"/>
      <path d="M20 120c30 -40 60 40 90 0v60q-45 30 -90 0z"/>
      <path d="M150 180a40 25 30 1 1 50 20l-20 30z"/>
      <path d="M300 200a50 50 0 1 1 60 10L330 160z"/>
      </g></svg>"#;
    round_trip("egriler.svg", svg.as_bytes());
}

/// Kullanıcının dosyaları depoda değildir; varsa denenir.
#[test]
fn ornek_dosyalar_ayni_doner() {
    let dir = FsPath::new(env!("CARGO_MANIFEST_DIR")).join("../../examples");
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        round_trip(&e.file_name().to_string_lossy(), &std::fs::read(e.path()).unwrap());
    }
}

/// Dosya sırası kesim sırasıdır: markalama, delik, dış hat.
#[test]
fn kesim_sirasi_ve_katmanlar() {
    let square = |a: f64, b: f64| {
        let line = |x, y| Segment::Line { to: [x, y] };
        Path::new(0, Contour { start: [a, a], segments: vec![line(b, a), line(b, b), line(a, b), line(a, a)] }, true)
    };
    let mut mark = Path::new(1, Contour { start: [1.0, 1.0], segments: vec![Segment::Line { to: [2.0, 1.0] }] }, false);
    mark.style = 1;
    let shape = Shape { outer: square(0.0, 50.0), holes: vec![square(10.0, 20.0)], lines: vec![mark], size: [50.0, 50.0], area: 2400.0 };
    let at = RigidTransform { translation: [5.0, 5.0], rotation_radians: 0.0, mirrored: false };
    let sheet = SheetOut {
        name: "1".into(),
        width: 60.0,
        height: 60.0,
        items: vec![Item { name: "p", shape: &shape, styles: &[], ops: &[Op::Cut, Op::Mark], at, row: 0, bands: [false; 4] }],
        outline: vec![[0.0, 0.0], [60.0, 0.0], [60.0, 40.0], [40.0, 60.0], [0.0, 60.0]],
        defects: vec![vec![[56.0, 1.0], [59.0, 1.0], [59.0, 5.0]]],
        ..Default::default()
    };
    let layers = Layers { cut: "KESİM/1".into(), ..Default::default() };
    for (r12, cut) in [(false, "KESİM_1"), (true, "KESIM_1")] {
        let bytes = dxf(std::slice::from_ref(&sheet), &Options { r12, layers: layers.clone(), ..Default::default() }).unwrap();
        let raw = read("a.dxf", &bytes).unwrap();
        let order: Vec<_> = raw.paths.iter().map(|p| (raw.styles[p.style].layer.as_str(), p.length().round())).collect();
        // Kesik köşeli plakanın çevresi: 240 − 2·20 + 20·√2 = 228,3
        assert_eq!(order, [("SHEET", 228.0), ("DEFECT", 12.0), ("MARK", 1.0), (cut, 40.0), (cut, 200.0)]);
        assert_eq!((raw.unit.mm, raw.unit.source), (1.0, snp_import::UnitSource::File));
    }
}
