//! Walking the streams a page's resources name, and those its forms name.
//!
//! A form can draw a form that draws a form, for as many as the file holds.
//! The functions that went through them called themselves for each, and some
//! five thousand levels ran a thread with two megabytes of stack out of it,
//! which ends the process. The walk here keeps its place in a list instead.

use std::collections::HashSet;

use lopdf::{Dictionary, Document, Object, ObjectId, Stream};

/// The `/XObject` streams of the resources it was let into, each once, in
/// the order they are named. What a stream names in turn comes right after
/// it, when the caller [enters](Self::enter) that stream's resources before
/// it asks for the next.
pub(crate) struct XObjectWalk<'a, 'v> {
    doc: &'a Document,
    /// The streams already met, which the caller keeps between two walks of
    /// one page.
    visited: &'v mut HashSet<ObjectId>,
    /// What is left of each dictionary the walk is in, the innermost last.
    open: Vec<<&'a Dictionary as IntoIterator>::IntoIter>,
}

impl<'a, 'v> XObjectWalk<'a, 'v> {
    /// A walk through what `resources` names.
    pub(crate) fn new(
        doc: &'a Document,
        resources: &'a Dictionary,
        visited: &'v mut HashSet<ObjectId>,
    ) -> Self {
        let mut walk = Self {
            doc,
            visited,
            open: Vec::new(),
        };
        walk.enter(resources);
        walk
    }

    /// Go through what `resources` names before anything else.
    pub(crate) fn enter(&mut self, resources: &'a Dictionary) {
        let named = match resources.get(b"XObject") {
            Ok(Object::Reference(id)) => self.doc.get_dictionary(*id).ok(),
            Ok(Object::Dictionary(dict)) => Some(dict),
            _ => None,
        };
        self.open.extend(named.map(IntoIterator::into_iter));
    }
}

impl<'a> Iterator for XObjectWalk<'a, '_> {
    type Item = &'a Stream;

    fn next(&mut self) -> Option<&'a Stream> {
        while let Some(named) = self.open.last_mut() {
            let Some((_, value)) = named.next() else {
                self.open.pop();
                continue;
            };
            let Ok(id) = value.as_reference() else {
                continue;
            };
            if !self.visited.insert(id) {
                continue;
            }
            if let Ok(stream) = self.doc.get_object(id).and_then(Object::as_stream) {
                return Some(stream);
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lopdf::dictionary;

    /// Resources that name each of `ids` once.
    fn naming(ids: &[ObjectId]) -> Dictionary {
        let mut named = Dictionary::new();
        for (at, id) in ids.iter().enumerate() {
            named.set(format!("X{at}"), Object::Reference(*id));
        }
        dictionary! { "XObject" => named }
    }

    fn form(doc: &mut Document, name: &str, inside: &[ObjectId]) -> ObjectId {
        let dict = dictionary! {
            "Subtype" => "Form",
            "Name" => name,
            "Resources" => naming(inside),
        };
        doc.add_object(Stream::new(dict, Vec::new()))
    }

    /// The names of the streams met, every form's resources entered.
    fn met(doc: &Document, resources: &Dictionary, visited: &mut HashSet<ObjectId>) -> Vec<String> {
        let mut walk = XObjectWalk::new(doc, resources, visited);
        let mut names = Vec::new();
        while let Some(stream) = walk.next() {
            let name = stream.dict.get(b"Name").and_then(Object::as_name).unwrap();
            names.push(String::from_utf8_lossy(name).into_owned());
            let inside = stream.dict.get(b"Resources").and_then(Object::as_dict);
            walk.enter(inside.unwrap());
        }
        names
    }

    #[test]
    fn what_a_form_names_comes_right_after_it_and_each_stream_once() {
        let mut doc = Document::with_version("1.5");
        let leaf = form(&mut doc, "leaf", &[]);
        let shared = form(&mut doc, "shared", &[leaf]);
        let first = form(&mut doc, "first", &[shared]);
        let second = form(&mut doc, "second", &[shared, leaf]);
        // Neither a dictionary nor an object the file does not hold is one.
        let no_stream = doc.add_object(dictionary! { "Subtype" => "Form" });
        let resources = naming(&[first, no_stream, (999, 0), second, first]);

        let mut visited = HashSet::new();
        assert_eq!(
            met(&doc, &resources, &mut visited),
            ["first", "shared", "leaf", "second"]
        );
        // What one walk of a page met, the next leaves out.
        assert!(met(&doc, &resources, &mut visited).is_empty());
    }

    #[test]
    fn a_dictionary_somewhere_else_is_found() {
        let mut doc = Document::with_version("1.5");
        let leaf = form(&mut doc, "leaf", &[]);
        let named = doc.add_object(dictionary! { "X0" => leaf });
        let resources = dictionary! { "XObject" => named };
        assert_eq!(met(&doc, &resources, &mut HashSet::new()), ["leaf"]);
        let resources = dictionary! { "Font" => named };
        assert!(met(&doc, &resources, &mut HashSet::new()).is_empty());
    }

    #[test]
    fn a_form_that_draws_itself_is_met_once() {
        let mut doc = Document::with_version("1.5");
        let id = doc.new_object_id();
        let dict = dictionary! { "Name" => "itself", "Resources" => naming(&[id]) };
        doc.objects
            .insert(id, Object::Stream(Stream::new(dict, Vec::new())));
        assert_eq!(met(&doc, &naming(&[id]), &mut HashSet::new()), ["itself"]);
    }

    #[test]
    fn forms_nested_as_deep_as_the_file_is_long_need_no_deeper_stack() {
        let mut doc = Document::with_version("1.5");
        let mut inside = form(&mut doc, "form", &[]);
        for _ in 1..50_000 {
            inside = form(&mut doc, "form", &[inside]);
        }
        let walk = move || met(&doc, &naming(&[inside]), &mut HashSet::new()).len();
        let thread = std::thread::Builder::new().stack_size(128 * 1024);
        assert_eq!(thread.spawn(walk).unwrap().join().unwrap(), 50_000);
    }
}
