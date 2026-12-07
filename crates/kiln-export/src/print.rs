//! PDF layout helpers shared by both engines: splitting a long page into paper
//! pages, and the print CSS for the Chromium engine.

/// Paper sizes for paged PDFs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Paper {
    A4,
    Letter,
}

impl Paper {
    /// Height ÷ width.
    pub fn ratio(self) -> f64 {
        match self {
            Paper::A4 => 297.0 / 210.0,
            Paper::Letter => 11.0 / 8.5,
        }
    }

    pub fn css(self) -> &'static str {
        match self {
            Paper::A4 => "A4",
            Paper::Letter => "letter",
        }
    }
}

/// Split a page `height` tall into pages at most `page_h` tall. Cuts go at the
/// lowest box bottom in `breaks` that falls in the last 40% of a page, so lines
/// and cards aren't sliced; with none there, the cut is at the page height.
pub fn page_ranges(height: f64, page_h: f64, breaks: &[f64]) -> Vec<(f64, f64)> {
    let mut out = Vec::new();
    if !(height > 0.0 && page_h >= 1.0) {
        return out;
    }
    let mut start = 0.0;
    while height - start > 0.5 && out.len() < 500 {
        let limit = start + page_h;
        if limit >= height {
            out.push((start, height));
            break;
        }
        let floor = start + page_h * 0.6;
        let cut = breaks
            .iter()
            .copied()
            .filter(|b| *b > floor && *b <= limit)
            .fold(None, |m: Option<f64>, b| Some(m.map_or(b, |m| m.max(b))))
            .unwrap_or(limit);
        out.push((start, cut));
        start = cut;
    }
    out
}

/// What the Chromium engine prints.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PrintLayout {
    /// One page per `.slide`, each `w`×`h` CSS pixels.
    Slides {
        w: f64,
        h: f64,
    },
    Paper(Paper),
}

/// CSS added to the page before Chromium prints it. Backgrounds are kept, and
/// slides become one page each.
pub fn print_css(layout: PrintLayout) -> String {
    let keep = "*{-webkit-print-color-adjust:exact !important;print-color-adjust:exact !important}";
    match layout {
        PrintLayout::Paper(p) => format!("@page{{size:{};margin:0}}{keep}", p.css()),
        PrintLayout::Slides { w, h } => format!(
            "@page{{size:{w}px {h}px;margin:0}}{keep}\
             @media print{{html,body{{margin:0 !important;padding:0 !important}}\
             .deck{{display:block !important;padding:0 !important;margin:0 !important;gap:0 !important}}\
             .slide{{width:{w}px !important;height:{h}px !important;margin:0 !important;border-radius:0 !important;\
             box-shadow:none !important;overflow:hidden !important;break-after:page;page-break-after:always}}\
             .slide:last-child{{break-after:auto;page-break-after:auto}}\
             .slide aside.notes{{display:none !important}}}}"
        ),
    }
}

/// Put `css` in a `<style>` at the end of `<head>` (or the start of the document).
pub fn add_style(html: &str, css: &str) -> String {
    let tag = format!("<style data-kiln-print>{css}</style>");
    let lower = html.to_ascii_lowercase();
    match lower.find("</head>") {
        Some(i) => format!("{}{tag}{}", &html[..i], &html[i..]),
        None => format!("{tag}{html}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pages_cut_at_box_bottoms_near_the_page_end() {
        // 1000px pages; a box ends at 930, so page 1 stops there.
        let r = page_ranges(2500.0, 1000.0, &[120.0, 500.0, 930.0, 1200.0, 1850.0]);
        assert_eq!(r, vec![(0.0, 930.0), (930.0, 1850.0), (1850.0, 2500.0)]);
        // No boxes in the last 40%: hard cuts.
        assert_eq!(
            page_ranges(2100.0, 1000.0, &[100.0]),
            vec![(0.0, 1000.0), (1000.0, 2000.0), (2000.0, 2100.0)]
        );
        assert_eq!(page_ranges(300.0, 1000.0, &[]), vec![(0.0, 300.0)]);
        assert!(page_ranges(0.0, 1000.0, &[]).is_empty());
    }

    #[test]
    fn print_css_for_slides_and_paper() {
        let s = print_css(PrintLayout::Slides {
            w: 1280.0,
            h: 720.0,
        });
        assert!(s.contains("@page{size:1280px 720px;margin:0}"));
        assert!(s.contains("break-after:page"));
        assert!(print_css(PrintLayout::Paper(Paper::Letter)).contains("size:letter"));
        let html = add_style(
            "<html><HEAD><title>x</title></HEAD><body></body></html>",
            "a{}",
        );
        assert!(html.contains("<style data-kiln-print>a{}</style></HEAD>"));
        assert!(add_style("<p>x</p>", "a{}").starts_with("<style"));
    }
}
