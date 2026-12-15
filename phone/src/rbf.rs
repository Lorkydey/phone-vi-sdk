//! Safe `RBF0` binary tree parser and serializer (GTA VI / RAGE UI format).
//!
//! Mirrors the `RBF0` grammar documented in FruitBasket's `edit.c` / `rbftree.py`
//! without unsafe scratch arenas or fixed global state.

use std::fmt;

pub const RBF0_MAGIC: &[u8; 4] = b"RBF0";
const MAX_NAMES: usize = 0xfb;
const MAX_DEPTH: usize = 200;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RbfError {
    NotRbf0,
    Truncated,
    InvalidType(u8),
    InvalidNameIndex(u8),
    TooManyNames,
    UnbalancedClose,
    DepthExceeded,
}

impl fmt::Display for RbfError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{self:?}")
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RbfNode {
    /// Element (`type == 0`): name, 6-byte header, child nodes.
    Element {
        name: String,
        hdr: [u8; 6],
        children: Vec<RbfNode>,
    },
    /// Attribute (`type != 0`): name, type byte (`0x10`/`0x20`/`0x30`/`0x40`/`0x50`/`0x60`), raw payload.
    Attr {
        name: String,
        atype: u8,
        raw: Vec<u8>,
    },
    /// Raw byte block (`0xfd 0xff`).
    Bytes(Vec<u8>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RbfDoc {
    /// Optional `0xfb 0xff` top header value.
    pub top: Option<u16>,
    /// Root-level children (RBF0 documents have a virtual root).
    pub children: Vec<RbfNode>,
}

fn rd16(b: &[u8], p: usize) -> Result<u16, RbfError> {
    let s = b.get(p..p + 2).ok_or(RbfError::Truncated)?;
    Ok(u16::from_le_bytes([s[0], s[1]]))
}

fn rd32(b: &[u8], p: usize) -> Result<u32, RbfError> {
    let s = b.get(p..p + 4).ok_or(RbfError::Truncated)?;
    Ok(u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
}

impl RbfDoc {
    /// Parses a raw `RBF0` byte slice into a mutable tree.
    pub fn parse(data: &[u8]) -> Result<Self, RbfError> {
        if data.len() < 4 || &data[..4] != RBF0_MAGIC {
            return Err(RbfError::NotRbf0);
        }

        let mut names: Vec<String> = Vec::new();
        let mut stack: Vec<Vec<RbfNode>> = vec![Vec::new()];
        let mut headers: Vec<(String, [u8; 6])> = Vec::new();
        let mut top: Option<u16> = None;
        let mut p = 4usize;

        while p < data.len() {
            if p + 2 > data.len() {
                return Err(RbfError::Truncated);
            }
            let idx = data[p];
            let ty = data[p + 1];
            p += 2;

            // Close current element
            if idx == 0xff && ty == 0xff {
                if headers.is_empty() {
                    return Err(RbfError::UnbalancedClose);
                }
                let children = stack.pop().ok_or(RbfError::UnbalancedClose)?;
                let (name, hdr) = headers.pop().ok_or(RbfError::UnbalancedClose)?;
                let parent = stack.last_mut().ok_or(RbfError::UnbalancedClose)?;
                parent.push(RbfNode::Element {
                    name,
                    hdr,
                    children,
                });
                continue;
            }

            // Raw bytes block
            if idx == 0xfd && ty == 0xff {
                let len = rd32(data, p)? as usize;
                p += 4;
                let bytes = data.get(p..p + len).ok_or(RbfError::Truncated)?;
                p += len;
                stack
                    .last_mut()
                    .ok_or(RbfError::UnbalancedClose)?
                    .push(RbfNode::Bytes(bytes.to_vec()));
                continue;
            }

            // Top marker
            if idx == 0xfb && ty == 0xff {
                top = Some(rd16(data, p)?);
                p += 2;
                continue;
            }

            let name = if idx as usize == names.len() {
                if names.len() >= MAX_NAMES {
                    return Err(RbfError::TooManyNames);
                }
                let nlen = rd16(data, p)? as usize;
                p += 2;
                let nbytes = data.get(p..p + nlen).ok_or(RbfError::Truncated)?;
                p += nlen;
                let s = String::from_utf8_lossy(nbytes).into_owned();
                names.push(s.clone());
                s
            } else if (idx as usize) < names.len() {
                names[idx as usize].clone()
            } else {
                return Err(RbfError::InvalidNameIndex(idx));
            };

            if ty == 0 {
                if headers.len() >= MAX_DEPTH {
                    return Err(RbfError::DepthExceeded);
                }
                let hdr_slice = data.get(p..p + 6).ok_or(RbfError::Truncated)?;
                p += 6;
                let mut hdr = [0u8; 6];
                hdr.copy_from_slice(hdr_slice);
                headers.push((name, hdr));
                stack.push(Vec::new());
            } else {
                let raw_len = match ty {
                    0x60 => 2 + rd16(data, p)? as usize,
                    0x10 | 0x40 => 8,
                    0x50 => 24,
                    0x20 | 0x30 => 0,
                    _ => return Err(RbfError::InvalidType(ty)),
                };
                let raw = data.get(p..p + raw_len).ok_or(RbfError::Truncated)?;
                p += raw_len;
                stack
                    .last_mut()
                    .ok_or(RbfError::UnbalancedClose)?
                    .push(RbfNode::Attr {
                        name,
                        atype: ty,
                        raw: raw.to_vec(),
                    });
            }
        }

        if !headers.is_empty() || stack.len() != 1 {
            return Err(RbfError::Truncated);
        }

        Ok(Self {
            top,
            children: stack.pop().unwrap_or_default(),
        })
    }

    /// Serializes this document back into valid `RBF0` bytes.
    pub fn serialize(&self) -> Result<Vec<u8>, RbfError> {
        let mut out = Vec::new();
        out.extend_from_slice(RBF0_MAGIC);
        let mut names: Vec<String> = Vec::new();

        fn write_ref(
            out: &mut Vec<u8>,
            names: &mut Vec<String>,
            name: &str,
            ty: u8,
        ) -> Result<(), RbfError> {
            if let Some(pos) = names.iter().position(|n| n == name) {
                out.push(pos as u8);
                out.push(ty);
                return Ok(());
            }
            if names.len() >= MAX_NAMES {
                return Err(RbfError::TooManyNames);
            }
            let idx = names.len() as u8;
            names.push(name.to_string());
            let nb = name.as_bytes();
            out.push(idx);
            out.push(ty);
            out.extend_from_slice(&(nb.len() as u16).to_le_bytes());
            out.extend_from_slice(nb);
            Ok(())
        }

        fn write_node(
            out: &mut Vec<u8>,
            names: &mut Vec<String>,
            node: &RbfNode,
            depth: usize,
        ) -> Result<(), RbfError> {
            if depth > MAX_DEPTH {
                return Err(RbfError::DepthExceeded);
            }
            match node {
                RbfNode::Element {
                    name,
                    hdr,
                    children,
                } => {
                    write_ref(out, names, name, 0)?;
                    out.extend_from_slice(hdr);
                    for c in children {
                        write_node(out, names, c, depth + 1)?;
                    }
                    out.extend_from_slice(&[0xff, 0xff]);
                }
                RbfNode::Attr { name, atype, raw } => {
                    write_ref(out, names, name, *atype)?;
                    out.extend_from_slice(raw);
                }
                RbfNode::Bytes(bytes) => {
                    out.extend_from_slice(&[0xfd, 0xff]);
                    out.extend_from_slice(&(bytes.len() as u32).to_le_bytes());
                    out.extend_from_slice(bytes);
                }
            }
            Ok(())
        }

        if let Some(top) = self.top {
            out.extend_from_slice(&[0xfb, 0xff]);
            out.extend_from_slice(&top.to_le_bytes());
        }
        for child in &self.children {
            write_node(&mut out, &mut names, child, 0)?;
        }
        Ok(out)
    }

    /// Finds the unique `Item` element containing a child element `child_name`
    /// whose raw byte text equals `value` (ignoring trailing NUL bytes).
    pub fn find_item_by_text(&self, child_name: &str, value: &str) -> Option<&RbfNode> {
        let mut hits = Vec::new();
        for c in &self.children {
            collect_items(c, child_name, value.as_bytes(), &mut hits);
        }
        if hits.len() == 1 {
            Some(hits[0])
        } else {
            None
        }
    }
}

fn node_text(node: &RbfNode) -> Option<&[u8]> {
    let RbfNode::Element { children, .. } = node else {
        return None;
    };
    for c in children {
        if let RbfNode::Bytes(b) = c {
            let mut end = b.len();
            while end > 0 && b[end - 1] == 0 {
                end -= 1;
            }
            return Some(&b[..end]);
        }
    }
    None
}

fn collect_items<'a>(
    node: &'a RbfNode,
    child_name: &str,
    value: &[u8],
    hits: &mut Vec<&'a RbfNode>,
) {
    let RbfNode::Element { name, children, .. } = node else {
        return;
    };
    if name == "Item" {
        let has_match = children.iter().any(|c| match c {
            RbfNode::Element { name: cn, .. } if cn == child_name => node_text(c) == Some(value),
            _ => false,
        });
        if has_match {
            hits.push(node);
        }
    }
    for c in children {
        collect_items(c, child_name, value, hits);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrips_nested_rbf0_document() {
        let doc = RbfDoc {
            top: Some(1),
            children: vec![RbfNode::Element {
                name: "Root".into(),
                hdr: [0, 0, 0, 0, 1, 0],
                children: vec![
                    RbfNode::Attr {
                        name: "Flag".into(),
                        atype: 0x20,
                        raw: vec![],
                    },
                    RbfNode::Element {
                        name: "Item".into(),
                        hdr: [0; 6],
                        children: vec![RbfNode::Element {
                            name: "Name".into(),
                            hdr: [0; 6],
                            children: vec![RbfNode::Bytes(b"GRD_HomeScreenContent\0".to_vec())],
                        }],
                    },
                ],
            }],
        };

        let bytes = doc.serialize().expect("serialize");
        let parsed = RbfDoc::parse(&bytes).expect("parse");
        assert_eq!(parsed, doc);
        assert!(parsed
            .find_item_by_text("Name", "GRD_HomeScreenContent")
            .is_some());
        assert!(parsed.find_item_by_text("Name", "Missing").is_none());
    }

    #[test]
    fn rejects_non_rbf0() {
        assert_eq!(RbfDoc::parse(b"PSIN1234"), Err(RbfError::NotRbf0));
    }

    #[test]
    fn rejects_unbalanced_close() {
        assert_eq!(
            RbfDoc::parse(&[b'R', b'B', b'F', b'0', 0xff, 0xff]),
            Err(RbfError::UnbalancedClose)
        );
    }
}
