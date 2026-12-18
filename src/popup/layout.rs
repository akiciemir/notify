//! Card positions in the work area (the screen minus the taskbar).

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Corner {
    BottomRight,
    BottomLeft,
    TopRight,
    TopLeft,
}

/// At 96 DPI.
pub const CARD_W: i32 = 360;
pub const CARD_H: i32 = 84;
pub const GAP: i32 = 8;
pub const MARGIN: i32 = 12;

impl Corner {
    /// `bottom-right` (default), `bottom-left`, `top-right`, `top-left`.
    pub fn parse(s: &str) -> Corner {
        match s.trim().to_ascii_lowercase().as_str() {
            "bottom-left" => Corner::BottomLeft,
            "top-right" => Corner::TopRight,
            "top-left" => Corner::TopLeft,
            _ => Corner::BottomRight,
        }
    }
}

/// One rect per visible card, oldest first; the newest sits nearest the corner.
pub fn rects(work: Rect, corner: Corner, dpi: u32, count: usize) -> Vec<Rect> {
    let s = |v: i32| v * dpi as i32 / 96;
    let (w, h, gap, margin) = (s(CARD_W), s(CARD_H), s(GAP), s(MARGIN));
    let right = matches!(corner, Corner::BottomRight | Corner::TopRight);
    let bottom = matches!(corner, Corner::BottomRight | Corner::BottomLeft);
    let x = if right {
        work.x + work.w - margin - w
    } else {
        work.x + margin
    };
    (0..count)
        .map(|i| {
            // Slot 0 touches the corner.
            let slot = (count - 1 - i) as i32;
            let offset = margin + slot * (h + gap);
            let y = if bottom {
                work.y + work.h - offset - h
            } else {
                work.y + offset
            };
            Rect { x, y, w, h }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const WORK: Rect = Rect {
        x: 0,
        y: 0,
        w: 1920,
        h: 1040,
    };

    #[test]
    fn layout_bottom_right_96dpi() {
        let r = rects(WORK, Corner::BottomRight, 96, 2);
        // Newest (last) nearest the corner.
        assert_eq!(
            r[1],
            Rect {
                x: 1548,
                y: 944,
                w: 360,
                h: 84
            }
        );
        assert_eq!(r[0].y, 852);
        assert_eq!(r[0].x, 1548);
    }

    #[test]
    fn layout_top_left() {
        let r = rects(WORK, Corner::TopLeft, 96, 2);
        assert_eq!(
            r[1],
            Rect {
                x: 12,
                y: 12,
                w: 360,
                h: 84
            }
        );
        assert_eq!(r[0].y, 104);
    }

    #[test]
    fn layout_scales_150() {
        let r = rects(WORK, Corner::BottomRight, 144, 1);
        assert_eq!((r[0].w, r[0].h), (540, 126));
        assert_eq!(r[0].x, 1920 - 18 - 540);
    }

    #[test]
    fn work_area_offset_respected() {
        let work = Rect {
            x: -1920,
            y: 40,
            w: 1920,
            h: 1040,
        };
        let r = rects(work, Corner::BottomRight, 96, 1);
        assert_eq!((r[0].x, r[0].y), (-1920 + 1548, 40 + 944));
    }

    #[test]
    fn corner_parse() {
        assert_eq!(Corner::parse("top-left"), Corner::TopLeft);
        assert_eq!(Corner::parse("bottom-left"), Corner::BottomLeft);
        assert_eq!(Corner::parse("top-right"), Corner::TopRight);
        assert_eq!(Corner::parse("nonsense"), Corner::BottomRight);
    }
}
