use super::*;

pub(super) struct Initial {
    pub(super) lines: usize,
    pub(super) rtl: bool,
    margin: bool,
    width_with_gap: f32,
    command: DrawCommand,
    hit: TextHitRegion,
    height: f32,
}

pub(super) fn prepare(
    settings: model::DropCap,
    hard_lines: &mut [HardLine],
    source: &str,
    node_id: &str,
    base_size: f32,
    line_height: f32,
    content_width: f32,
    indent: f32,
    fonts: &FontCatalog,
) -> Result<Option<Initial>, LayoutError> {
    if settings.position == model::DropCapPosition::None {
        return Ok(None);
    }
    let Some(line) = hard_lines.first_mut() else {
        return Ok(None);
    };
    let Some(token) = line.tokens.first() else {
        return Ok(None);
    };
    let InlineTokenKind::Text {
        text, properties, ..
    } = &token.kind
    else {
        return Ok(None);
    };
    let Some(initial) = source.graphemes(true).next() else {
        return Ok(None);
    };
    if token.start != 0
        || token.whitespace
        || !text.starts_with(initial)
        || text.len() != token.end - token.start
    {
        return Ok(None);
    }
    let lines = usize::from(settings.lines.clamp(2, 10));
    let baseline_shift = (lines - 1) as f32 * line_height;
    let resolved = resolve_font(fonts, properties, initial)?;
    let cap_ratio = fonts
        .with_face(resolved, |face| {
            face.capital_height()
                .map(|h| f32::from(h) / face.units_per_em() as f32)
        })
        .flatten()
        .filter(|r| *r > 0.0)
        .unwrap_or(0.7);
    let mut props = properties.clone();
    props.font_size_pt = Some(base_size + baseline_shift / cap_ratio);
    let shaped = shape_token_directed(
        initial,
        &props,
        fonts,
        direction_for_level(token.bidi_level),
    )?;
    let width = shaped.advance_pt;
    let gap = settings.distance_mm.clamp(0.0, 25.0) * MM_TO_PT;
    let margin = settings.position == model::DropCapPosition::Margin;
    if !margin && width + gap + indent >= content_width {
        return Ok(None);
    }
    let rtl = token.bidi_level % 2 != 0;
    let x = match (rtl, margin) {
        (false, false) => indent,
        (false, true) => indent - width - gap,
        (true, false) => content_width - width,
        (true, true) => content_width + gap,
    };
    let height = lines as f32 * line_height;
    let (command, hit) = vectorize_text_token(
        initial,
        0,
        initial.len(),
        node_id,
        0,
        rtl,
        &props,
        &shaped,
        x,
        1.0,
        width,
        height,
        fonts,
    )?;
    let mut command = command.translated(0.0, baseline_shift);
    let mut hit = hit.translated(0.0, baseline_shift);
    hit.rect = Rect::new(x, -base_size, width, height);
    if let DrawCommand::TextRun(run) = &mut command {
        Arc::make_mut(run).bounds = hit.rect;
    }
    let mut remainder = Vec::new();
    push_bidi_text_slice(
        &mut remainder,
        token,
        text,
        properties,
        initial.len(),
        text.len(),
        token.bidi_level,
        fonts,
    )?;
    line.tokens.splice(0..1, remainder);
    line.start_offset = initial.len();
    Ok(Some(Initial {
        lines,
        rtl,
        margin,
        width_with_gap: width + gap,
        command,
        hit,
        height,
    }))
}

impl Initial {
    pub(super) fn exclusion(&self) -> f32 {
        if self.margin {
            0.0
        } else {
            self.width_with_gap
        }
    }

    pub(super) fn attach(self, lines: &mut Vec<PreparedLine>) {
        let count = lines
            .iter()
            .take(self.lines)
            .take_while(|line| line.pagination_break.is_none())
            .count();
        if count == 0 {
            return;
        }
        // Keep the initial and its adjacent lines together at column and page boundaries.
        let following: Vec<_> = lines.drain(1..count).collect();
        let first = &mut lines[0];
        first.commands.insert(0, self.command);
        first.hit_regions.insert(0, self.hit);
        for next in following {
            let dy = first.height + next.ascent - first.ascent;
            first
                .commands
                .extend(next.commands.iter().map(|cmd| cmd.translated(0.0, dy)));
            first.hit_regions.extend(
                next.hit_regions
                    .iter()
                    .map(|region| region.translated(0.0, dy)),
            );
            first.height += next.height;
        }
        first.height = first.height.max(self.height);
        if self.margin {
            first.margin_overhang = if self.rtl {
                (0.0, self.width_with_gap)
            } else {
                (self.width_with_gap, 0.0)
            };
        }
    }
}
