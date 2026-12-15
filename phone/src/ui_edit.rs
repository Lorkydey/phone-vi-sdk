//! Safe `FBE1` edit-program interpreter (adapted from FruitBasket `edit.c`).
//!
//! Runs a compact binary edit program against a parsed [`RbfDoc`] so framework
//! UI patches (`phone_launcher`, `homescreen_main`, `app_tile`) contain zero
//! copyrighted game bytes and fail cleanly if an expected element is missing.

use crate::rbf::{RbfDoc, RbfError, RbfNode};

const FBE1_MAGIC: &[u8; 4] = b"FBE1";

// Lookup / clone ops
const OP_NAMED: u8 = 0x01;
const OP_BYID: u8 = 0x02;
const OP_KID: u8 = 0x03;
const OP_KIDN: u8 = 0x04;
const OP_GETA: u8 = 0x05;
const OP_CLONE: u8 = 0x07;

// Mutation ops
const OP_SETTEXT: u8 = 0x10;
const OP_RENAME: u8 = 0x15;
const OP_DROP: u8 = 0x20;
const OP_DROPA: u8 = 0x21;
const OP_APPEND: u8 = 0x30;
const OP_CHECKTEXT: u8 = 0x40;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EditError {
    BadProgram,
    Truncated,
    UnknownOp(u8),
    EmptyRegister(u8),
    NotFound(String),
    Ambiguous(String),
    TextMismatch { expected: String, found: String },
    Rbf(RbfError),
}

impl From<RbfError> for EditError {
    fn from(e: RbfError) -> Self {
        Self::Rbf(e)
    }
}

/// Path from `RbfDoc` root to a specific node inside the tree.
type NodePath = Vec<usize>;

fn get_node<'a>(doc: &'a RbfDoc, path: &[usize]) -> Option<&'a RbfNode> {
    let (&first, rest) = path.split_first()?;
    let mut cur = doc.children.get(first)?;
    for &idx in rest {
        match cur {
            RbfNode::Element { children, .. } => cur = children.get(idx)?,
            _ => return None,
        }
    }
    Some(cur)
}

fn get_node_mut<'a>(doc: &'a mut RbfDoc, path: &[usize]) -> Option<&'a mut RbfNode> {
    let (&first, rest) = path.split_first()?;
    let mut cur = doc.children.get_mut(first)?;
    for &idx in rest {
        match cur {
            RbfNode::Element { children, .. } => cur = children.get_mut(idx)?,
            _ => return None,
        }
    }
    Some(cur)
}

fn extract_text(node: &RbfNode) -> Option<String> {
    let RbfNode::Element { children, .. } = node else {
        return None;
    };
    for c in children {
        if let RbfNode::Bytes(b) = c {
            let mut end = b.len();
            while end > 0 && b[end - 1] == 0 {
                end -= 1;
            }
            return Some(String::from_utf8_lossy(&b[..end]).into_owned());
        }
    }
    None
}

fn has_child_text(node: &RbfNode, child_name: &str, value: &str) -> bool {
    let RbfNode::Element { children, .. } = node else {
        return false;
    };
    children.iter().any(|c| match c {
        RbfNode::Element { name, .. } if name == child_name => {
            extract_text(c).as_deref() == Some(value)
        }
        _ => false,
    })
}

fn collect_item_paths(
    node: &RbfNode,
    cur_path: &mut NodePath,
    child_name: &str,
    value: &str,
    hits: &mut Vec<NodePath>,
) {
    let RbfNode::Element { name, children, .. } = node else {
        return;
    };
    if name == "Item" && has_child_text(node, child_name, value) {
        hits.push(cur_path.clone());
    }
    for (i, c) in children.iter().enumerate() {
        cur_path.push(i);
        collect_item_paths(c, cur_path, child_name, value, hits);
        cur_path.pop();
    }
}

fn find_unique_item(
    doc: &RbfDoc,
    start: &[usize],
    child_name: &str,
    value: &str,
) -> Result<NodePath, EditError> {
    let mut hits = Vec::new();
    if start.is_empty() {
        for (i, c) in doc.children.iter().enumerate() {
            let mut path = vec![i];
            collect_item_paths(c, &mut path, child_name, value, &mut hits);
        }
    } else if let Some(node) = get_node(doc, start) {
        let mut path = start.to_vec();
        collect_item_paths(node, &mut path, child_name, value, &mut hits);
    }
    match hits.len() {
        0 => Err(EditError::NotFound(value.to_string())),
        1 => Ok(hits.pop().unwrap()),
        _ => Err(EditError::Ambiguous(value.to_string())),
    }
}

fn find_child_element(
    doc: &RbfDoc,
    parent: &[usize],
    target_name: &str,
    index: Option<usize>,
) -> Result<NodePath, EditError> {
    let children: &[RbfNode] = if parent.is_empty() {
        &doc.children
    } else {
        match get_node(doc, parent) {
            Some(RbfNode::Element { children, .. }) => children,
            _ => return Err(EditError::NotFound(target_name.to_string())),
        }
    };

    let mut matches = Vec::new();
    for (i, c) in children.iter().enumerate() {
        if let RbfNode::Element { name, .. } = c {
            if name == target_name {
                matches.push(i);
            }
        }
    }

    let chosen = match index {
        None if matches.len() == 1 => matches[0],
        Some(idx) if idx < matches.len() => matches[idx],
        None if matches.is_empty() => return Err(EditError::NotFound(target_name.to_string())),
        None => return Err(EditError::Ambiguous(target_name.to_string())),
        Some(_) => return Err(EditError::NotFound(target_name.to_string())),
    };

    let mut path = parent.to_vec();
    path.push(chosen);
    Ok(path)
}

fn find_child_attr(doc: &RbfDoc, parent: &[usize], attr_name: &str) -> Result<NodePath, EditError> {
    let children: &[RbfNode] = if parent.is_empty() {
        &doc.children
    } else {
        match get_node(doc, parent) {
            Some(RbfNode::Element { children, .. }) => children,
            _ => return Err(EditError::NotFound(attr_name.to_string())),
        }
    };
    for (i, c) in children.iter().enumerate() {
        if let RbfNode::Attr { name, .. } = c {
            if name == attr_name {
                let mut path = parent.to_vec();
                path.push(i);
                return Ok(path);
            }
        }
    }
    Err(EditError::NotFound(attr_name.to_string()))
}

struct Cursor<'a> {
    buf: &'a [u8],
    pos: usize,
}

impl<'a> Cursor<'a> {
    fn u8(&mut self) -> Result<u8, EditError> {
        let v = *self.buf.get(self.pos).ok_or(EditError::Truncated)?;
        self.pos += 1;
        Ok(v)
    }
    fn u16(&mut self) -> Result<u16, EditError> {
        let s = self
            .buf
            .get(self.pos..self.pos + 2)
            .ok_or(EditError::Truncated)?;
        self.pos += 2;
        Ok(u16::from_le_bytes([s[0], s[1]]))
    }
    fn u32(&mut self) -> Result<u32, EditError> {
        let s = self
            .buf
            .get(self.pos..self.pos + 4)
            .ok_or(EditError::Truncated)?;
        self.pos += 4;
        Ok(u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
    }
    fn string(&mut self) -> Result<String, EditError> {
        let len = self.u16()? as usize;
        let s = self
            .buf
            .get(self.pos..self.pos + len)
            .ok_or(EditError::Truncated)?;
        self.pos += len;
        Ok(String::from_utf8_lossy(s).into_owned())
    }
    fn bytes(&mut self, len: usize) -> Result<&'a [u8], EditError> {
        let s = self
            .buf
            .get(self.pos..self.pos + len)
            .ok_or(EditError::Truncated)?;
        self.pos += len;
        Ok(s)
    }
}

/// Applies an `FBE1` edit program to `orig` RBF0 bytes and returns the edited RBF0 bytes.
pub fn apply_program(prog: &[u8], orig: &[u8]) -> Result<Vec<u8>, EditError> {
    if prog.len() < 8 || &prog[..4] != FBE1_MAGIC {
        return Err(EditError::BadProgram);
    }
    let body_len = u32::from_le_bytes([prog[4], prog[5], prog[6], prog[7]]) as usize;
    if body_len > prog.len() - 8 {
        return Err(EditError::Truncated);
    }

    let mut doc = RbfDoc::parse(orig)?;
    let mut cur = Cursor {
        buf: &prog[8..8 + body_len],
        pos: 0,
    };

    let mut regs: Vec<Option<NodePath>> = vec![None; 256];
    let mut detached: Vec<Option<RbfNode>> = vec![None; 256];
    regs[0] = Some(Vec::new()); // virtual root

    while cur.pos < cur.buf.len() {
        let op = cur.u8()?;
        match op {
            OP_NAMED | OP_BYID => {
                let dst = cur.u8()? as usize;
                let src_reg = cur.u8()?;
                let s = cur.string()?;
                let src = regs[src_reg as usize]
                    .as_ref()
                    .ok_or(EditError::EmptyRegister(src_reg))?;
                let child_name = if op == OP_NAMED { "Name" } else { "ID" };
                regs[dst] = Some(find_unique_item(&doc, src, child_name, &s)?);
            }
            OP_KID | OP_KIDN => {
                let dst = cur.u8()? as usize;
                let src_reg = cur.u8()?;
                let s = cur.string()?;
                let idx = if op == OP_KIDN {
                    Some(cur.u16()? as usize)
                } else {
                    None
                };
                let src = regs[src_reg as usize]
                    .as_ref()
                    .ok_or(EditError::EmptyRegister(src_reg))?;
                regs[dst] = Some(find_child_element(&doc, src, &s, idx)?);
            }
            OP_GETA => {
                let dst = cur.u8()? as usize;
                let src_reg = cur.u8()?;
                let s = cur.string()?;
                let src = regs[src_reg as usize]
                    .as_ref()
                    .ok_or(EditError::EmptyRegister(src_reg))?;
                regs[dst] = Some(find_child_attr(&doc, src, &s)?);
            }
            OP_CLONE => {
                let dst = cur.u8()? as usize;
                let src_reg = cur.u8()?;
                let src = regs[src_reg as usize]
                    .as_ref()
                    .ok_or(EditError::EmptyRegister(src_reg))?;
                let cloned = get_node(&doc, src)
                    .cloned()
                    .ok_or(EditError::EmptyRegister(src_reg))?;
                detached[dst] = Some(cloned);
                regs[dst] = None;
            }
            OP_SETTEXT => {
                let r = cur.u8()?;
                let new_text = cur.string()?;
                let path = regs[r as usize]
                    .as_ref()
                    .ok_or(EditError::EmptyRegister(r))?;
                let node = get_node_mut(&mut doc, path).ok_or(EditError::EmptyRegister(r))?;
                let RbfNode::Element { children, .. } = node else {
                    return Err(EditError::NotFound("text element".into()));
                };
                let mut found = false;
                for c in children.iter_mut() {
                    if let RbfNode::Bytes(b) = c {
                        b.clear();
                        b.extend_from_slice(new_text.as_bytes());
                        b.push(0);
                        found = true;
                        break;
                    }
                }
                if !found {
                    return Err(EditError::NotFound("text bytes".into()));
                }
            }
            OP_CHECKTEXT => {
                let r = cur.u8()?;
                let expected = cur.string()?;
                let path = regs[r as usize]
                    .as_ref()
                    .ok_or(EditError::EmptyRegister(r))?;
                let node = get_node(&doc, path).ok_or(EditError::EmptyRegister(r))?;
                let found = extract_text(node).unwrap_or_default();
                if found != expected {
                    return Err(EditError::TextMismatch { expected, found });
                }
            }
            OP_RENAME => {
                let r = cur.u8()?;
                let new_name = cur.string()?;
                let path = regs[r as usize]
                    .as_ref()
                    .ok_or(EditError::EmptyRegister(r))?;
                let node = get_node_mut(&mut doc, path).ok_or(EditError::EmptyRegister(r))?;
                match node {
                    RbfNode::Element { name, .. } | RbfNode::Attr { name, .. } => *name = new_name,
                    RbfNode::Bytes(_) => return Err(EditError::NotFound("renameable node".into())),
                }
            }
            OP_DROP | OP_DROPA => {
                let r = cur.u8()?;
                let target = cur.string()?;
                let path = regs[r as usize]
                    .as_ref()
                    .ok_or(EditError::EmptyRegister(r))?;
                let node = get_node_mut(&mut doc, path).ok_or(EditError::EmptyRegister(r))?;
                let RbfNode::Element { children, .. } = node else {
                    return Err(EditError::NotFound(target));
                };
                children.retain(|c| match (op, c) {
                    (OP_DROP, RbfNode::Element { name, .. }) => name != &target,
                    (OP_DROPA, RbfNode::Attr { name, .. }) => name != &target,
                    _ => true,
                });
            }
            OP_APPEND => {
                let dst_reg = cur.u8()?;
                let mode = cur.u8()?;
                let child = if mode == 0 {
                    let src_reg = cur.u8()? as usize;
                    if let Some(node) = detached[src_reg].take() {
                        node
                    } else if let Some(src_path) = regs[src_reg].as_ref() {
                        get_node(&doc, src_path)
                            .cloned()
                            .ok_or(EditError::EmptyRegister(src_reg as u8))?
                    } else {
                        return Err(EditError::EmptyRegister(src_reg as u8));
                    }
                } else {
                    let flen = cur.u32()? as usize;
                    let frag = cur.bytes(flen)?;
                    let parsed = RbfDoc::parse(frag)?;
                    if parsed.children.len() != 1 {
                        return Err(EditError::BadProgram);
                    }
                    parsed.children.into_iter().next().unwrap()
                };
                let dst_path = regs[dst_reg as usize]
                    .as_ref()
                    .ok_or(EditError::EmptyRegister(dst_reg))?;
                let parent =
                    get_node_mut(&mut doc, dst_path).ok_or(EditError::EmptyRegister(dst_reg))?;
                let RbfNode::Element { children, .. } = parent else {
                    return Err(EditError::NotFound("append target".into()));
                };
                children.push(child);
            }
            other => return Err(EditError::UnknownOp(other)),
        }
    }

    Ok(doc.serialize()?)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn push_str(out: &mut Vec<u8>, s: &str) {
        let b = s.as_bytes();
        out.extend_from_slice(&(b.len() as u16).to_le_bytes());
        out.extend_from_slice(b);
    }

    fn build_prog(body: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend_from_slice(FBE1_MAGIC);
        out.extend_from_slice(&(body.len() as u32).to_le_bytes());
        out.extend_from_slice(body);
        out
    }

    #[test]
    fn checktext_and_settext_edit_works() {
        let orig = RbfDoc {
            top: Some(1),
            children: vec![RbfNode::Element {
                name: "Item".into(),
                hdr: [0; 6],
                children: vec![RbfNode::Element {
                    name: "Name".into(),
                    hdr: [0; 6],
                    children: vec![RbfNode::Bytes(b"GRD_AppName\0".to_vec())],
                }],
            }],
        }
        .serialize()
        .unwrap();

        let mut body = Vec::new();
        // OP_NAMED r1, r0, "GRD_AppName"
        body.extend_from_slice(&[OP_NAMED, 1, 0]);
        push_str(&mut body, "GRD_AppName");
        // OP_KID r2, r1, "Name"
        body.extend_from_slice(&[OP_KID, 2, 1]);
        push_str(&mut body, "Name");
        // OP_CHECKTEXT r2, "GRD_AppName"
        body.extend_from_slice(&[OP_CHECKTEXT, 2]);
        push_str(&mut body, "GRD_AppName");
        // OP_SETTEXT r2, "iFruit_Store"
        body.extend_from_slice(&[OP_SETTEXT, 2]);
        push_str(&mut body, "iFruit_Store");

        let prog = build_prog(&body);
        let edited = apply_program(&prog, &orig).expect("edit ok");
        let parsed = RbfDoc::parse(&edited).unwrap();
        assert!(parsed.find_item_by_text("Name", "iFruit_Store").is_some());
    }

    #[test]
    fn fails_cleanly_on_text_mismatch() {
        let orig = RbfDoc {
            top: Some(1),
            children: vec![RbfNode::Element {
                name: "Item".into(),
                hdr: [0; 6],
                children: vec![RbfNode::Element {
                    name: "Name".into(),
                    hdr: [0; 6],
                    children: vec![RbfNode::Bytes(b"Actual\0".to_vec())],
                }],
            }],
        }
        .serialize()
        .unwrap();

        let mut body = Vec::new();
        body.extend_from_slice(&[OP_NAMED, 1, 0]);
        push_str(&mut body, "Actual");
        body.extend_from_slice(&[OP_KID, 2, 1]);
        push_str(&mut body, "Name");
        body.extend_from_slice(&[OP_CHECKTEXT, 2]);
        push_str(&mut body, "Wrong");

        let res = apply_program(&build_prog(&body), &orig);
        assert_eq!(
            res,
            Err(EditError::TextMismatch {
                expected: "Wrong".into(),
                found: "Actual".into()
            })
        );
    }
}
