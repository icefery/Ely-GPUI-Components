use super::*;

/// A folded stretch's size, as the viewer says it.
pub(super) fn unchanged(cx: &App, count: usize) -> SharedString {
    i18n::text(
        cx,
        if count == 1 {
            "git.diff.unchanged.one"
        } else {
            "git.diff.unchanged.other"
        },
        &[("n", &count.to_string())],
    )
}

pub(super) fn viewport_width(
    bounds: &gpui::Entity<SplitBounds>,
    window: &Window,
    cx: &App,
) -> Pixels {
    let width = bounds.read(cx).area.size.width;
    if width > Pixels::ZERO {
        width
    } else {
        window.viewport_size().width
    }
}

struct MeasuredDiff {
    stretches: Rc<Vec<Stretch>>,
    family: SharedString,
    size: Pixels,
    weight: Option<FontWeight>,
    line_height: f32,
    syntax: Option<&'static Syntax>,
    layout: DiffLayout,
    open: Vec<usize>,
    closable: bool,
    notes: bool,
    folds: bool,
    headers: bool,
    code_folds: bool,
    folded_code: Vec<(DiffSide, usize)>,
    code: [Pixels; 3],
    header: Pixels,
}

pub(super) struct Metrics {
    pub font_size: Pixels,
    pub leading: f32,
    pub weight: FontWeight,
    pub number_width: Pixels,
    pub fold_width: Pixels,
    pub divider_width: Pixels,
    pub split: bool,
    pub split_ratio: f32,
    pub viewport_width: Pixels,
    pub gap: Pixels,
}

fn text_width(
    text: impl IntoElement,
    family: SharedString,
    font_size: Pixels,
    weight: FontWeight,
    window: &mut Window,
    cx: &mut App,
) -> Pixels {
    div()
        .font_family(family)
        .text_size(font_size)
        .font_weight(weight)
        .whitespace_nowrap()
        .child(text)
        .into_any_element()
        .layout_as_root(
            gpui::size(
                gpui::AvailableSpace::MaxContent,
                gpui::AvailableSpace::MaxContent,
            ),
            window,
            cx,
        )
        .width
}

fn measure_line(
    line: &DiffLine,
    colors: &crate::theme::Palette,
    syntax: Option<&Syntax>,
    family: &SharedString,
    metrics: &Metrics,
    window: &mut Window,
    cx: &mut App,
) -> Pixels {
    let text = code(line, colors, syntax, Range::default(), (&[], None), cx);
    text_width(
        div().whitespace_nowrap().child(text),
        family.clone(),
        metrics.font_size,
        metrics.weight,
        window,
        cx,
    )
}

pub(super) fn scroll_layout(
    viewer: &DiffViewer,
    rows: &[Shown],
    colors: &crate::theme::Palette,
    family: &SharedString,
    metrics: Metrics,
    window: &mut Window,
    cx: &mut App,
) -> (Pixels, Pixels) {
    let measure_state = window.use_keyed_state((viewer.id.clone(), "measure"), cx, |_, _| {
        None::<MeasuredDiff>
    });
    let measured = measure_state.read(cx).as_ref().is_some_and(|measured| {
        Rc::ptr_eq(&measured.stretches, &viewer.stretches)
            && measured.family == *family
            && measured.size == metrics.font_size
            && measured.weight == viewer.font_weight
            && measured.line_height == metrics.leading
            && measured.syntax.map(|syntax| syntax as *const Syntax)
                == viewer.syntax.map(|syntax| syntax as *const Syntax)
            && measured.layout == viewer.layout
            && measured.open == viewer.open
            && measured.closable == viewer.on_close.is_some()
            && measured.notes == viewer.no_newline_note
            && measured.folds == viewer.fold_controls
            && measured.headers == viewer.hunk_headers
            && measured.code_folds == viewer.code_folds
            && measured.folded_code == viewer.folded_code
    });
    if !measured {
        let mut code_width = [Pixels::ZERO; 3];
        let mut header_width = Pixels::ZERO;
        for row in rows.iter() {
            match row {
                Shown::Line(_, line) => {
                    code_width[0] = code_width[0].max(measure_line(
                        line,
                        colors,
                        viewer.syntax,
                        family,
                        &metrics,
                        window,
                        cx,
                    ));
                }
                Shown::Pair(left, right) => {
                    if let Some((_, line)) = left {
                        code_width[1] = code_width[1].max(measure_line(
                            line,
                            colors,
                            viewer.syntax,
                            family,
                            &metrics,
                            window,
                            cx,
                        ));
                    }
                    if let Some((_, line)) = right {
                        code_width[2] = code_width[2].max(measure_line(
                            line,
                            colors,
                            viewer.syntax,
                            family,
                            &metrics,
                            window,
                            cx,
                        ));
                    }
                }
                Shown::Header(_, header) => {
                    header_width = header_width.max(text_width(
                        header.clone(),
                        family.clone(),
                        metrics.font_size,
                        metrics.weight,
                        window,
                        cx,
                    ));
                }
                Shown::Fold(fold) => {
                    let label = format!("⋯ {}", unchanged(cx, fold.count));
                    header_width = header_width.max(text_width(
                        label,
                        family.clone(),
                        metrics.font_size,
                        metrics.weight,
                        window,
                        cx,
                    ));
                }
                Shown::Note { .. } => {}
            }
        }
        measure_state.update(cx, |state, _| {
            *state = Some(MeasuredDiff {
                stretches: viewer.stretches.clone(),
                family: family.clone(),
                size: metrics.font_size,
                weight: viewer.font_weight,
                line_height: metrics.leading,
                syntax: viewer.syntax,
                layout: viewer.layout,
                open: viewer.open.clone(),
                closable: viewer.on_close.is_some(),
                notes: viewer.no_newline_note,
                folds: viewer.fold_controls,
                headers: viewer.hunk_headers,
                code_folds: viewer.code_folds,
                folded_code: viewer.folded_code.clone(),
                code: code_width,
                header: header_width,
            });
        });
    }
    let (code_width, header_width) = {
        let state = measure_state.read(cx);
        let measured = state.as_ref().expect("the diff was measured above");
        (measured.code, measured.header)
    };
    let header_width = header_width + metrics.gap * 2.0 + px(26.0);
    let sign_width = text_width(
        "−",
        family.clone(),
        metrics.font_size,
        metrics.weight,
        window,
        cx,
    );
    let fold_extra = if viewer.code_folds {
        metrics.fold_width + metrics.gap
    } else {
        Pixels::ZERO
    };
    let fixed_unified =
        metrics.number_width * 2.0 + metrics.gap * 5.0 + sign_width + px(26.0) + fold_extra;
    let fixed_split_side = metrics.number_width + metrics.gap * 3.0 + px(26.0) + fold_extra;
    let extent = if metrics.split {
        let available = (metrics.viewport_width - metrics.divider_width).max(Pixels::ZERO);
        let left_pane = available * metrics.split_ratio;
        let right_pane = available * (1.0 - metrics.split_ratio);
        let left_extent = left_pane
            .max(fixed_split_side + code_width[1])
            .max(header_width);
        let right_extent = right_pane
            .max(fixed_split_side + code_width[2])
            .max(header_width);
        let max_x = (left_extent - left_pane)
            .max(right_extent - right_pane)
            .max(Pixels::ZERO);
        metrics.viewport_width + max_x
    } else {
        metrics
            .viewport_width
            .max(fixed_unified + code_width[0])
            .max(header_width)
    };
    let row_width = if metrics.viewport_width > Pixels::ZERO {
        metrics.viewport_width
    } else {
        extent
    };
    (extent, row_width)
}

pub(super) fn offset_row(
    content: AnyElement,
    extent: Pixels,
    row_width: Pixels,
    offset_x: Pixels,
) -> AnyElement {
    div()
        .relative()
        .w_full()
        .min_w(extent)
        .child(div().relative().left(-offset_x).w(row_width).child(content))
        .into_any_element()
}
