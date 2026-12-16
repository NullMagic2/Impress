//! Plain-text newlines are paragraph boundaries. Explicit Inline::LineBreak
//! objects remain soft breaks. Older versions stored pasted prose in one run;
//! repair that structure on opening without changing run formatting or styles.
use super::*;
use anchor_maps::AnchorMapping;

impl EditorState {
    pub(super) fn insert_multiline_text(&mut self, text: &str) -> Result<(), String> {
        let position=self.focus_position().ok_or("no active caret")?;
        let paragraph=self.paragraph(&position.node_id).ok_or("caret paragraph not found")?;
        let normalized=text.replace("\r\n","\n").replace('\r',"\n");
        let fragment=ClipboardFragment {
            paragraphs: normalized.split('\n').map(|part| {
                let mut run=TextRun::plain(part);
                run.properties=self.typing_properties.clone();run.style=self.typing_style.clone();
                ClipboardParagraph {origin:None,style:paragraph.style.clone(),
                    properties:paragraph.properties.clone(),content:vec![Inline::Text(run)]}
            }).collect(),
            plain_text:normalized,
            ..Default::default()
        };
        // Reuse the semantic multi-paragraph paste transaction: this also
        // preserves suffix text, nested containers, references and one Undo.
        self.paste_fragment(&fragment)
    }
}

pub(super) fn normalize_document(document:&mut Document) {
    let mut mappings=Vec::new();
    for section in &mut document.sections {
        blocks(&mut section.blocks,&mut mappings);
        for stream in section.header_footers_mut() {blocks(&mut stream.blocks,&mut mappings);}
    }
    for note in document.review.footnotes.values_mut() {blocks(&mut note.blocks,&mut mappings);}
    for mapping in mappings {
        mapping.apply(&mut document.review);
        for control in document.content_controls.values_mut() {mapping.control_range(&mut control.range);}
    }
}

fn blocks(items:&mut model::Shared<Vec<Block>>, mappings:&mut Vec<AnchorMapping>) {
    let mut index=0;
    while index<items.len() {
        match &mut items[index] {
            Block::Paragraph(paragraph)=>{
                nested(&mut paragraph.content,mappings);
                if let Some((parts,changes))=split_legacy(paragraph) {
                    let count=parts.len();
                    items.splice(index..=index,parts.into_iter().map(Block::Paragraph));
                    mappings.extend(changes);index+=count;continue;
                }
            }
            Block::Table(table)=>for row in &mut table.rows {for cell in &mut row.cells {blocks(&mut cell.blocks,mappings);}},
            _=>{}
        }
        index+=1;
    }
}

fn nested(items:&mut [Inline],mappings:&mut Vec<AnchorMapping>) {
    for item in items {match item {
        Inline::Hyperlink(link)=>nested(&mut link.content,mappings),
        Inline::TextBox(boxed)=>blocks(&mut boxed.blocks,mappings),
        _=>{}
    }}
}

fn breaks(items:&[Inline],offset:&mut usize,out:&mut Vec<(usize,usize)>) {
    for item in items {match item {
        Inline::Text(run)=>{
            for (index,ch) in run.text.char_indices() {
                if ch=='\n' || ch=='\r' {out.push((*offset+index,1));}
            }
            *offset+=run.text.len();
        }
        Inline::Hyperlink(link)=>breaks(&link.content,offset,out),
        _=>*offset+=inline_flat_len(item)
    }}
}

fn split_legacy(paragraph:&Paragraph)->Option<(Vec<Paragraph>,Vec<AnchorMapping>)> {
    let mut separators=Vec::new();breaks(&paragraph.content,&mut 0,&mut separators);
    if separators.is_empty() {return None;}
    // CRLF is one boundary, including when its two bytes span text runs.
    let text=paragraph_flat_text(paragraph);
    let mut merged:Vec<(usize,usize)>=Vec::new();
    for (at,len) in separators {
        if let Some((previous,width))=merged.last_mut() {
            if *width==1 && *previous+*width==at && text.as_bytes()[*previous]==b'\r' && text.as_bytes()[at]==b'\n' {
                *width+=len;continue;
            }
        }
        merged.push((at,len));
    }
    let mut parts=Vec::new();let mut mappings=Vec::new();
    let mut remaining=paragraph.content.to_vec();let mut consumed=0;
    let mut id=paragraph.id.clone();
    for (at,width) in merged {
        let local=at-consumed;
        let (left,rest)=split_content(&remaining,local).ok()?;
        let (_,right)=split_content(&rest,width).ok()?;
        let mut part=paragraph.clone();part.id=id.clone();part.content=normalized_content(left).into();parts.push(part);
        let next=NodeId::new();
        mappings.push(AnchorMapping::Replace{paragraph:id.clone(),start:local,end:local+width,inserted:0});
        mappings.push(AnchorMapping::Split{left:id,right:next.clone(),at:local});
        id=next;remaining=right;consumed=at+width;
    }
    let mut last=paragraph.clone();last.id=id;last.content=normalized_content(remaining).into();parts.push(last);
    Some((parts,mappings))
}
