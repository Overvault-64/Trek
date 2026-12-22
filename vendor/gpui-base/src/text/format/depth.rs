//! Trek: how deep a document may nest.
//!
//! Reading and drawing a tree recurse once a level, and a stack that runs out ends the process: it
//! isn't a panic, so nothing can catch it. Text decides the depth (a line of `>`s, HTML left open),
//! so it is limited here. What lies deeper stays, in order, without the nesting: the blocks and
//! words a level holds move up into the last level that is kept.
//!
//! Every walk in this file keeps its own list of what is left instead of recursing.

use std::rc::Rc;

use html5ever::{LocalName, QualName, local_name, namespace_url, ns};
use markdown::mdast::Node;
use markup5ever_rcdom::{Node as HtmlNode, NodeData};

use crate::text::node::BlockNode;

/// Levels of quotes, lists, list items and HTML containers that are drawn. A list takes two levels,
/// so twelve lists inside each other keep their indents. Drawing one level takes the most stack:
/// about 20 KB in a debug build, out of the 1 MB a window's thread may have.
pub(super) const MAX_BLOCKS: usize = 24;

/// Levels of the parsers' own trees, which only the conversion to blocks walks, some of it on
/// threads with 512 KB. More than `MAX_BLOCKS`: many of these levels draw nothing themselves.
pub(super) const MAX_NODES: usize = 32;

/// Flatten what the Markdown parser nested deeper than `MAX_NODES`.
pub(super) fn limit_markdown(root: &mut Node) {
    let mut todo = vec![(root, 0)];
    while let Some((node, depth)) = todo.pop() {
        // A list holds nothing but items, so the level below it is the one flattened.
        let flat = depth >= MAX_NODES && !matches!(node, Node::List(_));
        let Some(children) = node.children_mut() else {
            continue;
        };
        if flat {
            let mut rest = std::mem::take(children);
            rest.reverse();
            while let Some(mut node) = rest.pop() {
                let nests = nests(&node);
                match node.children_mut() {
                    Some(inner) if nests => rest.extend(std::mem::take(inner).into_iter().rev()),
                    _ => children.push(node),
                }
            }
        }
        todo.extend(children.iter_mut().map(|child| (child, depth + 1)));
    }
}

/// Whether Markdown can put this node inside another of its kind.
fn nests(node: &Node) -> bool {
    matches!(
        node,
        Node::Blockquote(_)
            | Node::List(_)
            | Node::ListItem(_)
            | Node::FootnoteDefinition(_)
            | Node::Emphasis(_)
            | Node::Strong(_)
            | Node::Delete(_)
            | Node::Link(_)
            | Node::LinkReference(_)
            | Node::MdxJsxFlowElement(_)
            | Node::MdxJsxTextElement(_)
    )
}

/// Flatten what the HTML parser nested deeper than `MAX_NODES`.
pub(super) fn limit_html(document: &Rc<HtmlNode>) {
    let mut todo = vec![(document.clone(), 0)];
    while let Some((node, depth)) = todo.pop() {
        // A list keeps its items and a table its rows and cells, which hold the text. Foreign
        // markup can nest those names without end, so only for a few levels.
        let flat = depth >= MAX_NODES && (depth >= MAX_NODES + 4 || !holds_parts(&node));
        if !flat {
            todo.extend(node.children.borrow().iter().map(|c| (c.clone(), depth + 1)));
            continue;
        }
        let mut rest = node.children.take();
        rest.reverse();
        let mut kept = vec![];
        while let Some(node) = rest.pop() {
            if !is_deep(&node) {
                kept.push(node);
                continue;
            }
            let is_block = super::html::is_block(&node);
            let inner = node.children.take().into_iter().rev();
            // The words of a block that goes stay a paragraph, apart from those of the next one.
            rest.extend(inner.map(|child| match &child.data {
                NodeData::Text { .. } if is_block => paragraph_of(child),
                _ => child,
            }));
        }
        node.children.replace(kept);
    }
}

/// Whether an element holds elements that hold elements. One that doesn't is a paragraph, an item
/// or a cell with its words and their marks, and stays as it is.
fn is_deep(node: &HtmlNode) -> bool {
    let is_element = |node: &Rc<HtmlNode>| matches!(node.data, NodeData::Element { .. });
    (node.children.borrow().iter()).any(|child| child.children.borrow().iter().any(is_element))
}

fn paragraph_of(text: Rc<HtmlNode>) -> Rc<HtmlNode> {
    let paragraph = HtmlNode::new(NodeData::Element {
        name: QualName::new(None, ns!(html), local_name!("p")),
        attrs: Default::default(),
        template_contents: Default::default(),
        mathml_annotation_xml_integration_point: false,
    });
    paragraph.children.replace(vec![text]);
    paragraph
}

fn holds_parts(node: &HtmlNode) -> bool {
    const PARTS: [LocalName; 7] = [
        local_name!("ul"),
        local_name!("ol"),
        local_name!("table"),
        local_name!("thead"),
        local_name!("tbody"),
        local_name!("tfoot"),
        local_name!("tr"),
    ];
    matches!(&node.data, NodeData::Element { name, .. } if PARTS.contains(&name.local))
}

/// Flatten the blocks nested deeper than `MAX_BLOCKS`: HTML inside Markdown adds its levels to
/// those around it.
pub(super) fn limit_blocks(blocks: &mut [BlockNode]) {
    let mut todo: Vec<_> = blocks.iter_mut().map(|block| (block, 1)).collect();
    while let Some((block, depth)) = todo.pop() {
        let is_list = matches!(block, BlockNode::List { .. });
        let Some(children) = children_mut(block) else {
            continue;
        };
        if depth >= MAX_BLOCKS && !is_list {
            let mut rest = std::mem::take(children);
            rest.reverse();
            while let Some(mut block) = rest.pop() {
                match children_mut(&mut block) {
                    Some(inner) => rest.extend(std::mem::take(inner).into_iter().rev()),
                    None => children.push(block),
                }
            }
        }
        todo.extend(children.iter_mut().map(|child| (child, depth + 1)));
    }
}

fn children_mut(block: &mut BlockNode) -> Option<&mut Vec<BlockNode>> {
    match block {
        BlockNode::Root { children, .. }
        | BlockNode::Blockquote { children, .. }
        | BlockNode::List { children, .. }
        | BlockNode::ListItem { children, .. } => Some(children),
        _ => None,
    }
}
