//! Formatting comes from compiled glyphs, so local rules, fallback fonts and
//! computed Typst expressions agree with the preview rather than an old model.
use super::*;
use std::{ops::Range, collections::HashMap};
type SpanCache = HashMap<typst::syntax::Span, (Option<Range<usize>>, (bool,bool))>;
use typst::{World, WorldExt};
use typst::syntax::{ast, LinkedNode, Side};
use typst::visualize::Paint;

#[derive(Clone, Debug)]
pub struct SourceText {
    pub range: Option<Range<usize>>,
    pub bounds: Rect,
    pub paragraph: Option<usize>,
    pub ink_edges: Option<(f32, f32)>,
    pub character: model::CharacterProperties,
}

/// One insertion boundary in main-source bytes and page coordinates.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SourceCaret {
    pub byte: usize,
    pub top: Point,
    pub bottom: Point,
    /// Prefer the start of the new visual line when the source byte is shared.
    pub leading: bool,
}

fn hex(paint: &Paint) -> Option<String> {
    match paint { Paint::Solid(c) => Some(c.to_hex().to_string()), _ => None }
}
pub(super) fn rectangle(matrix: Affine2D, x: f32, y: f32, w: f32, h: f32) -> Rect {
    let points = [Point::new(x,y),Point::new(x+w,y),Point::new(x,y+h),Point::new(x+w,y+h)].map(|p|matrix.map_point(p));
    let x = points.iter().map(|p|p.x).fold(f32::INFINITY,f32::min);
    let y = points.iter().map(|p|p.y).fold(f32::INFINITY,f32::min);
    Rect::new(x,y,points.iter().map(|p|p.x).fold(f32::NEG_INFINITY,f32::max)-x,
        points.iter().map(|p|p.y).fold(f32::NEG_INFINITY,f32::max)-y)
}
fn wrappers(world: &impl World, span: typst::syntax::Span) -> (bool,bool) {
    let Some(id) = span.id() else { return (false,false); };
    let (Ok(source),Some(range)) = (world.source(id),world.range(span)) else { return (false,false); };
    let root = LinkedNode::new(source.root());
    let Some(leaf) = root.leaf_at(range.start,Side::After) else { return (false,false); };
    let mut node = Some(&leaf); let mut underline=false; let mut highlight=false;
    while let Some(n) = node {
        if let Some(call) = n.get().cast::<ast::FuncCall>() {
            if let ast::Expr::Ident(name) = call.callee() {
                underline |= name.as_str()=="underline";
                highlight |= name.as_str()=="highlight";
            }
        }
        node=n.parent();
    }
    (underline,highlight)
}

type ParagraphIndex = HashMap<typst::syntax::Span, usize>;

/// Keep inline formatting in its enclosing paragraph. Block boundaries and
/// explicit paragraph breaks start a new group on either side.
pub(super) fn paragraph_index(world: &impl World) -> ParagraphIndex {
    fn visit(node: LinkedNode, paragraph: &mut usize, index: &mut ParagraphIndex) {
        use typst::syntax::SyntaxKind;
        let boundary = matches!(node.kind(), SyntaxKind::Parbreak | SyntaxKind::Heading
            | SyntaxKind::ListItem | SyntaxKind::EnumItem | SyntaxKind::TermItem)
            || node.get().cast::<ast::FuncCall>().is_some_and(|call|
                matches!(call.callee(), ast::Expr::Ident(name) if matches!(name.as_str(),
                    "block" | "par" | "align" | "parbreak" | "pagebreak")));
        if boundary { *paragraph = node.offset(); }
        index.insert(node.span(), *paragraph);
        for child in node.children() { visit(child, paragraph, index); }
        if boundary { *paragraph = node.range().end; }
    }
    let mut index = HashMap::new();
    if let Ok(source) = world.source(world.main()) {
        visit(LinkedNode::new(source.root()), &mut 0, &mut index);
    }
    index
}

pub(super) fn inspect(frame: &Frame, world: &impl World, paragraphs: &ParagraphIndex) -> (Vec<SourceText>, Vec<SourceCaret>) {
    let mut text = Vec::new(); let mut backgrounds = Vec::new();
    let mut carets = Vec::new();
    walk(frame,Affine2D::IDENTITY,world,paragraphs,&mut text,&mut backgrounds,&mut HashMap::new(), &mut carets);
    for run in &mut text {
        if run.character.highlight.as_deref()==Some("pending") {
            let middle=Point::new(run.bounds.x+run.bounds.width/2.0,run.bounds.y+run.bounds.height/2.0);
            run.character.highlight=backgrounds.iter().rev().find(|(bounds,_)|
                middle.x>=bounds.x && middle.x<=bounds.x+bounds.width
                && middle.y>=bounds.y && middle.y<=bounds.y+bounds.height).map(|(_,color)|color.clone());
        }
    }
    (text, carets)
}
fn walk(frame: &Frame, parent: Affine2D, world: &impl World, paragraphs: &ParagraphIndex, out: &mut Vec<SourceText>, backgrounds: &mut Vec<(Rect,String)>, cache: &mut SpanCache, carets: &mut Vec<SourceCaret>) {
    for (point,item) in frame.items() {
        let positioned=Affine2D::translation(point.x.to_pt() as f32,point.y.to_pt() as f32).then(parent);
        match item {
            FrameItem::Group(group) => {
                let t=group.transform;
                let matrix=Affine2D {sx:t.sx.get() as f32,kx:t.kx.get() as f32,ky:t.ky.get() as f32,sy:t.sy.get() as f32,tx:t.tx.to_pt() as f32,ty:t.ty.to_pt() as f32};
                walk(&group.frame,matrix.then(positioned),world,paragraphs,out,backgrounds,cache,carets);
            }
            FrameItem::Shape(shape,_) => if let (Geometry::Rect(size),Some(fill))=(&shape.geometry,&shape.fill) {
                if let Some(color)=hex(fill) { backgrounds.push((rectangle(positioned,0.0,0.0,size.x.to_pt() as f32,size.y.to_pt() as f32),color)); }
            },
            FrameItem::Text(item) => {
                let size=item.size.to_pt() as f32;
                let variant=item.font.info().variant;
                let mut language=item.lang.as_str().to_owned();
                if let Some(region)=item.region { language.push('-');language.push_str(&region.as_str()); }
                let mut advance=0.0;
                let rtl = item.glyphs.windows(2).find(|pair| pair[0].range.start != pair[1].range.start)
                    .is_some_and(|pair| pair[0].range.start > pair[1].range.start);
                let mut glyphs = item.glyphs.iter();
                let mut last_cluster = None;
                while let Some(glyph) = glyphs.next() {
                    let width=glyph.x_advance.at(item.size).to_pt() as f32;
                    let (span,(underline,highlight))=cache.entry(glyph.span.0).or_insert_with(||
                        (world.range(glyph.span.0),wrappers(world,glyph.span.0))).clone();
                    let range=span.filter(|_| glyph.span.0.id()==Some(world.main())).map(|span| {
                        let start=(span.start+usize::from(glyph.span.1)).min(span.end);
                        start..(start+glyph.range().len()).min(span.end)
                    });
                    // A mark and its base can share one source range. Only
                    // the first glyph in the cluster owns its boundaries.
                    if let Some(range) = range.as_ref().filter(|r| !r.is_empty())
                        && last_cluster != Some((glyph.span, glyph.range.start)) {
                        let mut cluster_width = width;
                        for other in glyphs.clone().take_while(|other| other.range == glyph.range && other.span == glyph.span) {
                            cluster_width += other.x_advance.at(item.size).to_pt() as f32;
                        }
                        let (head, tail) = if rtl { (advance + cluster_width, advance) } else { (advance, advance + cluster_width) };
                        for (byte, x, leading) in [(range.start, head, true), (range.end, tail, false)] {
                            carets.push(SourceCaret { byte, leading,
                                top: positioned.map_point(Point::new(x, -size * 0.85)),
                                bottom: positioned.map_point(Point::new(x, size * 0.25)) });
                        }
                    }
                    let bounds=rectangle(positioned,advance,-size*0.85,width.max(size*0.15),size*1.15);
                    let ink_edges = item.font.ttf().glyph_bounding_box(ttf_parser::GlyphId(glyph.id)).map(|b| {
                        let scale = size / item.font.units_per_em() as f32;
                        let ink = rectangle(positioned,
                            advance + glyph.x_offset.at(item.size).to_pt() as f32 + f32::from(b.x_min) * scale,
                            -glyph.y_offset.at(item.size).to_pt() as f32 - f32::from(b.y_max) * scale,
                            (f32::from(b.x_max)-f32::from(b.x_min))*scale, (f32::from(b.y_max)-f32::from(b.y_min))*scale);
                        (ink.x,ink.max_x())
                    });
                    let paragraph = paragraphs.get(&glyph.span.0).copied();
                    let record=SourceText {range,bounds,paragraph,ink_edges,character:model::CharacterProperties {
                        font_family:Some(item.font.info().family.to_string()),font_size_pt:Some(size),
                        bold:Some(variant.weight.to_number()>=600),italic:Some(variant.style!=typst::text::FontStyle::Normal),
                        color:hex(&item.fill),language:Some(language.clone()),underline:Some(underline),
                        highlight:highlight.then(||"pending".into()),..Default::default()
                    }};
                    if let Some(last)=out.last_mut().filter(|last|
                        last.paragraph == paragraph && last.character==record.character && (last.bounds.y-record.bounds.y).abs()<0.01
                        && last.range.as_ref().zip(record.range.as_ref()).is_some_and(|(a,b)|a.end==b.start)) {
                        if let Some((left, right)) = ink_edges {
                            last.ink_edges = Some(last.ink_edges.map_or((left, right), |(a,b)| (left.min(a), right.max(b))));
                        }
                        last.range.as_mut().unwrap().end=record.range.as_ref().unwrap().end;
                        let x=last.bounds.x.min(record.bounds.x);let right=last.bounds.max_x().max(record.bounds.max_x());
                        last.bounds.x=x;last.bounds.width=right-x;
                    } else {out.push(record);}
                    last_cluster = Some((glyph.span, glyph.range.start));
                    advance+=width;
                }
            }
            _=>{}
        }
    }
}
