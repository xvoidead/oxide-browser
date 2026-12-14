use oxide_browser::layout::*;

const WORDS: &[Word<'static>] = &[
    Word {
        text: "Один",
        link: None,
    },
    Word {
        text: "два",
        link: Some(7),
    },
    Word {
        text: "три",
        link: Some(7),
    },
];

fn block() -> Block<'static> {
    Block {
        words: WORDS,
        padding: 2,
        line_height: 10,
        space: 2,
    }
}

fn page(width: u32) -> Layout<'static> {
    Layout::flow(width, &[block(), block()], |s| s.chars().count() as u32 * 2).unwrap()
}

#[test]
fn geometry_at_two_widths() {
    let snapshot = |width| {
        let layout = page(width);
        let view = layout.viewport(100, 0);
        let coords = view.visible().map(|f| (f.x, f.y)).collect::<Vec<_>>();
        (layout.height(), coords)
    };
    assert_eq!(
        snapshot(28),
        (
            28,
            vec![(2, 2), (12, 2), (20, 2), (2, 16), (12, 16), (20, 16)]
        )
    );
    assert_eq!(
        snapshot(20),
        (
            48,
            vec![(2, 2), (12, 2), (2, 12), (2, 26), (12, 26), (2, 36)]
        )
    );
}

#[test]
fn partially_visible_lines_and_link_edges() {
    let layout = page(20);
    let view = layout.viewport(10, 7);
    assert_eq!(view.visible().count(), 3);
    assert_eq!(view.link_at(12, 0), Some(7));
    assert_eq!(view.link_at(18, 0), None);
    assert_eq!(view.link_at(12, 5), None);
    assert_eq!(view.link_at(2, 5), Some(7));
    assert_eq!(view.link_at(2, 10), None);
    assert_eq!(layout.viewport(10, u32::MAX).scroll_offset(), 38);
    assert_eq!(layout.viewport(0, 7).visible().count(), 0);
}

#[test]
fn oversized_words_and_empty_blocks() {
    let empty = Block {
        words: &[],
        ..block()
    };
    let layout = Layout::flow(4, &[empty, block()], |_| 100).unwrap();
    assert_eq!(layout.height(), 38);
    let view = layout.viewport(50, 9);
    assert_eq!(view.scroll_offset(), 0);
    assert_eq!(view.link_at(3, 16), Some(7));
    assert_eq!(view.link_at(4, 16), None);
    assert_eq!(page(0).viewport(100, 0).visible().count(), 0);
}

#[test]
fn invalid_metrics_return_errors() {
    assert!(matches!(
        Layout::flow(20, &[block()], |_| u32::MAX),
        Err(LayoutError::CoordinateOverflow)
    ));
    assert!(matches!(
        Layout::flow(
            20,
            &[Block {
                line_height: 0,
                ..block()
            }],
            |_| 1
        ),
        Err(LayoutError::ZeroLineHeight)
    ));
}
