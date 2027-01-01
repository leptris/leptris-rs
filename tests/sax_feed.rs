//! Incremental chunk-feed SAX parser (`leptris-rs#218`): parity with
//! one-shot `sax::parse` across arbitrary chunk boundaries (including
//! split tags, references, comments/CDATA/PI/DOCTYPE and multi-byte
//! UTF-8 sequences), final-chunk semantics, diagnostics, namespace
//! events and panic containment.

use leptris::sax::{self, Handler, SaxParser};
use leptris::Error;
use std::cell::{Cell, RefCell};
use std::io::Read;
use std::rc::Rc;

#[derive(Debug, Clone, PartialEq, Eq)]
enum Event {
    StartDocument,
    EndDocument,
    Start(String, Vec<(String, String)>),
    End(String),
    Text(String),
    Comment(String),
    CData(String),
    Pi(String, String),
    StartNs(String, String),
    EndNs(String),
    Error(String, i32, i32),
}

fn collector() -> (Rc<RefCell<Vec<Event>>>, Handler<'static>) {
    let events: Rc<RefCell<Vec<Event>>> = Rc::new(RefCell::new(Vec::new()));
    let mut h = Handler::default();

    let e = Rc::clone(&events);
    h.start_document = Some(Box::new(move || e.borrow_mut().push(Event::StartDocument)));
    let e = Rc::clone(&events);
    h.end_document = Some(Box::new(move || e.borrow_mut().push(Event::EndDocument)));
    let e = Rc::clone(&events);
    h.start_element = Some(Box::new(move |name, attrs| {
        e.borrow_mut()
            .push(Event::Start(name.to_string(), attrs.to_vec()))
    }));
    let e = Rc::clone(&events);
    h.end_element = Some(Box::new(move |name| {
        e.borrow_mut().push(Event::End(name.to_string()))
    }));
    let e = Rc::clone(&events);
    h.characters = Some(Box::new(move |text| {
        e.borrow_mut().push(Event::Text(text.to_string()))
    }));
    let e = Rc::clone(&events);
    h.comment = Some(Box::new(move |text| {
        e.borrow_mut().push(Event::Comment(text.to_string()))
    }));
    let e = Rc::clone(&events);
    h.cdata = Some(Box::new(move |text| {
        e.borrow_mut().push(Event::CData(text.to_string()))
    }));
    let e = Rc::clone(&events);
    h.processing_instruction = Some(Box::new(move |target, data| {
        e.borrow_mut()
            .push(Event::Pi(target.to_string(), data.to_string()))
    }));
    let e = Rc::clone(&events);
    h.start_prefix_mapping = Some(Box::new(move |prefix, uri| {
        e.borrow_mut()
            .push(Event::StartNs(prefix.to_string(), uri.to_string()))
    }));
    let e = Rc::clone(&events);
    h.end_prefix_mapping = Some(Box::new(move |prefix| {
        e.borrow_mut().push(Event::EndNs(prefix.to_string()))
    }));
    let e = Rc::clone(&events);
    h.error = Some(Box::new(move |message, line, column| {
        e.borrow_mut()
            .push(Event::Error(message.to_string(), line, column))
    }));
    (events, h)
}

fn parse_one_shot(xml: &[u8]) -> (leptris::Result<()>, Vec<Event>) {
    let (events, mut h) = collector();
    let result = sax::parse(xml, &mut h);
    drop(h);
    let events = events.borrow().clone();
    (result, events)
}

/// Feed every chunk non-final and the last chunk via `feed_final`.
fn parse_chunks(chunks: &[&[u8]]) -> (leptris::Result<()>, Vec<Event>) {
    let (events, h) = collector();
    let mut parser = Some(SaxParser::new(h).expect("create parser"));
    let result = if let Some((last, init)) = chunks.split_last() {
        let mut failed = None;
        for chunk in init {
            if let Err(e) = parser.as_mut().unwrap().feed(chunk) {
                failed = Some(e);
                break;
            }
        }
        match failed {
            Some(e) => Err(e),
            None => parser.as_mut().unwrap().feed_final(last),
        }
    } else {
        parser.take().unwrap().finish()
    };
    drop(parser);
    let events = events.borrow().clone();
    (result, events)
}

/// Feed every chunk non-final, then `finish()` with an empty final chunk.
fn parse_chunks_then_finish(chunks: &[&[u8]]) -> (leptris::Result<()>, Vec<Event>) {
    let (events, h) = collector();
    let mut parser = Some(SaxParser::new(h).expect("create parser"));
    let mut result = Ok(());
    for chunk in chunks {
        if let Err(e) = parser.as_mut().unwrap().feed(chunk) {
            result = Err(e);
            break;
        }
    }
    if result.is_ok() {
        result = parser.take().unwrap().finish();
    }
    drop(parser);
    let events = events.borrow().clone();
    (result, events)
}

/// Merge adjacent `Text` events: the engine's SAX contract allows a
/// single text node to arrive in several `characters` callbacks when
/// fed in chunks, so only the concatenated text is comparable.
fn coalesce(events: Vec<Event>) -> Vec<Event> {
    let mut out: Vec<Event> = Vec::new();
    for event in events {
        if let Event::Text(next) = &event {
            if let Some(Event::Text(prev)) = out.last_mut() {
                prev.push_str(next);
                continue;
            }
        }
        out.push(event);
    }
    out
}

fn text_of(events: &[Event]) -> String {
    let mut out = String::new();
    for event in events {
        if let Event::Text(text) = event {
            out.push_str(text);
        }
    }
    out
}

const RICH: &[u8] = concat!(
    "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n",
    "<!-- leading comment -->\n",
    "<?target some data?>\n",
    "<!DOCTYPE root [<!ENTITY greeting \"héllo\">]>\n",
    "<root xmlns=\"urn:default\" xmlns:p=\"urn:p\" id=\"r1\">\n",
    "  <p:item p:attr=\"välue\" plain=\"a &amp; b\">Téxt &amp; &#x1F600; &greeting; fin</p:item>\n",
    "  <item><![CDATA[<raw>&not-entity\u{e9}]]></item>\n",
    "  <empty/>",
    "  <lines>line1\r\nline2\rline3</lines>\n",
    "</root>\n"
)
.as_bytes();

/// `RICH` with a UTF-8 BOM in front.
fn rich_with_bom() -> Vec<u8> {
    let mut v = vec![0xEF, 0xBB, 0xBF];
    v.extend_from_slice(RICH);
    v
}

/* ---------------- parity: one-shot vs chunked ---------------- */

#[test]
fn rich_document_single_feed_matches_one_shot() {
    let (one_res, one_events) = parse_one_shot(RICH);
    assert_eq!(one_res, Ok(()), "one-shot parse of RICH failed");

    // A single final chunk takes the engine's one-shot fast path too:
    // the event stream must be identical, not merely equivalent.
    let (chunk_res, chunk_events) = parse_chunks(&[RICH]);
    assert_eq!(chunk_res, Ok(()));
    assert_eq!(
        chunk_events, one_events,
        "single final feed must match one-shot sax::parse exactly"
    );

    // Sanity-check the RICH event stream itself.
    assert_eq!(chunk_events[0], Event::StartDocument);
    assert_eq!(
        chunk_events.last().unwrap(),
        &Event::EndDocument,
        "end_document must be last"
    );
    assert!(chunk_events.contains(&Event::Comment(" leading comment ".into())));
    assert!(chunk_events.contains(&Event::Pi("target".into(), "some data".into())));
    assert!(chunk_events.contains(&Event::CData("<raw>&not-entity\u{e9}".into())));
    // DOCTYPE internal-subset entity expansion in text (the whitespace
    // between elements is character data too).
    assert!(
        text_of(&chunk_events).contains("Téxt & 😀 héllo fin"),
        "text events: {:?}",
        text_of(&chunk_events)
    );
    // XML declaration is skipped, not reported as a "xml" PI.
    assert!(!chunk_events
        .iter()
        .any(|e| matches!(e, Event::Pi(t, _) if t == "xml")));
}

#[test]
fn every_byte_split_matches_one_shot() {
    let (one_res, one_events) = parse_one_shot(RICH);
    assert_eq!(one_res, Ok(()));
    let expected = coalesce(one_events);
    assert!(
        RICH.windows(2).any(|w| w[0] >= 0x80 && w[1] >= 0x80),
        "RICH must contain a multi-byte UTF-8 character"
    );

    for split in 1..RICH.len() {
        let (a, b) = RICH.split_at(split);
        let (res, events) = parse_chunks(&[a, b]);
        assert_eq!(res, Ok(()), "split at byte {split} failed");
        assert_eq!(
            coalesce(events),
            expected,
            "split at byte {split} diverged from one-shot events"
        );
    }
}

#[test]
fn every_byte_split_with_finish_matches_one_shot() {
    let (_, one_events) = parse_one_shot(RICH);
    let expected = coalesce(one_events);
    for split in 1..RICH.len() {
        let (a, b) = RICH.split_at(split);
        let (res, events) = parse_chunks_then_finish(&[a, b]);
        assert_eq!(res, Ok(()), "split at byte {split} failed");
        assert_eq!(
            coalesce(events),
            expected,
            "split at byte {split} (finish) diverged from one-shot events"
        );
    }
}

#[test]
fn small_chunk_sizes_match_one_shot() {
    let (_, one_events) = parse_one_shot(RICH);
    let expected = coalesce(one_events);
    for size in 1..=7 {
        let chunks: Vec<&[u8]> = RICH.chunks(size).collect();
        let (res, events) = parse_chunks(&chunks);
        assert_eq!(res, Ok(()), "chunk size {size} failed");
        assert_eq!(
            coalesce(events),
            expected,
            "chunk size {size} diverged from one-shot events"
        );

        let (res, events) = parse_chunks_then_finish(&chunks);
        assert_eq!(res, Ok(()), "chunk size {size} (finish) failed");
        assert_eq!(
            coalesce(events),
            expected,
            "chunk size {size} (finish) diverged from one-shot events"
        );
    }
}

#[test]
fn bom_split_across_chunks_matches_one_shot() {
    let doc = rich_with_bom();
    let (one_res, one_events) = parse_one_shot(&doc);
    assert_eq!(one_res, Ok(()));
    let expected = coalesce(one_events);

    // Split inside the three-byte BOM (after 1 and after 2 bytes), and
    // also feed the whole document one byte at a time.
    for split in [1usize, 2] {
        let (a, b) = doc.split_at(split);
        let (res, events) = parse_chunks(&[a, b]);
        assert_eq!(res, Ok(()), "BOM split at {split} failed");
        assert_eq!(coalesce(events), expected, "BOM split at {split}");
    }
    let chunks: Vec<&[u8]> = doc.chunks(1).collect();
    let (res, events) = parse_chunks(&chunks);
    assert_eq!(res, Ok(()));
    assert_eq!(coalesce(events), expected, "BOM one-byte chunks");
}

#[test]
fn split_utf8_sequences_are_not_replaced() {
    let doc = "<r>aé€😀b</r>".as_bytes();
    let (one_res, one_events) = parse_one_shot(doc);
    assert_eq!(one_res, Ok(()));
    assert_eq!(text_of(&one_events), "aé€😀b");

    // Every boundary inside every multi-byte character (two-, three-
    // and four-byte sequences) must survive without U+FFFD.
    for split in 1..doc.len() {
        let (a, b) = doc.split_at(split);
        let (res, events) = parse_chunks(&[a, b]);
        assert_eq!(res, Ok(()), "split at {split}");
        let text = text_of(&events);
        assert_eq!(text, "aé€😀b", "split at byte {split}");
        assert!(
            !text.contains('\u{FFFD}'),
            "replacement character at split {split}: {text:?}"
        );
    }

    // One byte at a time through `finish()`.
    let chunks: Vec<&[u8]> = doc.chunks(1).collect();
    let (res, events) = parse_chunks_then_finish(&chunks);
    assert_eq!(res, Ok(()));
    assert_eq!(text_of(&events), "aé€😀b");
}

#[test]
fn invalid_utf8_split_across_chunks_matches_one_shot_lossy() {
    // Invalid bytes (and a broken multi-byte sequence) followed by
    // valid text: every split point must produce the same lossy text
    // and event stream as one-shot parsing.
    let doc = b"<r>a\xFFb\xC3\x28c</r>";
    let (one_res, one_events) = parse_one_shot(doc);
    assert_eq!(one_res, Ok(()));
    // One-shot parity is compared against the raw `leptris_sax_parse`
    // behavior: a single lossy decode of the text run.
    assert_eq!(text_of(&one_events), "a\u{FFFD}b\u{FFFD}(c");
    let expected = coalesce(one_events);
    for split in 1..doc.len() {
        let (a, b) = doc.split_at(split);
        let (res, events) = parse_chunks(&[a, b]);
        assert_eq!(res, Ok(()), "split at {split}");
        assert_eq!(coalesce(events), expected, "split at byte {split}");
    }
}

/* ---------------- event content ---------------- */

#[test]
fn text_cdata_comment_pi_and_doctype_are_delivered() {
    let doc = concat!(
        "<?xml version=\"1.0\"?>\n",
        "<!DOCTYPE doc [<!ENTITY ent \"expanded\">]>\n",
        "<!-- pre --><?pi-a one?>\n",
        "<doc>text &amp; &ent;<![CDATA[<raw>&amp;]]>",
        "<!-- mid --><?pi-b two?></doc>"
    )
    .as_bytes();
    let (res, events) = parse_one_shot(doc);
    assert_eq!(res, Ok(()));

    // The SAX handler has no DOCTYPE callback: the declaration is
    // consumed (its internal entity expands) and not surfaced as an
    // event.
    assert!(!events
        .iter()
        .any(|e| matches!(e, Event::Start(n, _) if n == "DOCTYPE")));
    assert!(events.contains(&Event::Comment(" pre ".into())));
    assert!(events.contains(&Event::Comment(" mid ".into())));
    assert!(events.contains(&Event::Pi("pi-a".into(), "one".into())));
    assert!(events.contains(&Event::Pi("pi-b".into(), "two".into())));
    assert!(events.contains(&Event::CData("<raw>&amp;".into())));
    assert_eq!(text_of(&events), "text & expanded");
    assert_eq!(
        events
            .iter()
            .filter(|e| matches!(e, Event::CData(_)))
            .count(),
        1
    );
    assert_eq!(
        events
            .iter()
            .filter(|e| matches!(e, Event::Comment(_)))
            .count(),
        2
    );

    // Chunked (3-byte chunks) yields the same event stream.
    let chunks: Vec<&[u8]> = doc.chunks(3).collect();
    let (res, chunked) = parse_chunks(&chunks);
    assert_eq!(res, Ok(()));
    assert_eq!(coalesce(chunked), coalesce(events));
}

#[test]
fn namespaces_events_resolve_element_and_attribute_prefixes() {
    let doc: &[u8] = b"<root xmlns=\"urn:d\" xmlns:p=\"urn:p\">\
        <p:child p:attr=\"v\" plain=\"x\"/>\
        <child xmlns:q=\"urn:q\"/></root>";
    let (res, events) = parse_chunks(&[&doc[..20], &doc[20..44], &doc[44..]]);
    assert_eq!(res, Ok(()));

    // Walk the event stream maintaining the namespace scope: the
    // engine reports QNames as written plus start/end prefix mappings.
    type QName = (String, String, String);
    let mut scope: Vec<(String, String)> = Vec::new();
    let mut resolved: Vec<(QName, Vec<QName>)> = Vec::new();
    let mut root_ended = false;
    let mut end_ns_after_root = false;

    for event in &events {
        match event {
            Event::StartNs(prefix, uri) => {
                scope.push((prefix.clone(), uri.clone()));
            }
            Event::Start(qname, attrs) => {
                let (elem_prefix, elem_local) = match qname.split_once(':') {
                    Some((p, l)) => (p, l),
                    None => ("", qname.as_str()),
                };
                let elem_uri = scope
                    .iter()
                    .rev()
                    .find(|(p, _)| p == elem_prefix)
                    .map(|(_, u)| u.clone())
                    .unwrap_or_default();
                let mut resolved_attrs = Vec::new();
                for (name, value) in attrs {
                    if name == "xmlns" || name.starts_with("xmlns:") {
                        continue;
                    }
                    let (prefix, local) = match name.split_once(':') {
                        Some((p, l)) => (p, l),
                        None => ("", name.as_str()),
                    };
                    // Unprefixed attributes are in no namespace.
                    let uri = if prefix.is_empty() {
                        String::new()
                    } else {
                        scope
                            .iter()
                            .rev()
                            .find(|(p, _)| p == prefix)
                            .map(|(_, u)| u.clone())
                            .unwrap_or_default()
                    };
                    resolved_attrs.push((uri, prefix.to_string(), format!("{local}={value}")));
                }
                resolved.push((
                    (elem_uri, elem_prefix.to_string(), elem_local.to_string()),
                    resolved_attrs,
                ));
            }
            Event::End(name) => {
                root_ended |= name == "root";
            }
            Event::EndNs(prefix) => {
                if root_ended {
                    end_ns_after_root = true;
                }
                if let Some(pos) = scope.iter().rposition(|(p, _)| p == prefix) {
                    scope.remove(pos);
                }
            }
            _ => {}
        }
    }

    // root resolves to the default namespace; p:child to urn:p;
    // p:attr to urn:p; plain to no namespace.
    assert_eq!(resolved[0].0, ("urn:d".into(), "".into(), "root".into()));
    assert_eq!(resolved[1].0, ("urn:p".into(), "p".into(), "child".into()));
    assert_eq!(
        resolved[1].1,
        vec![
            ("urn:p".to_string(), "p".to_string(), "attr=v".to_string()),
            (String::new(), String::new(), "plain=x".to_string()),
        ]
    );
    assert_eq!(resolved[2].0, ("urn:d".into(), "".into(), "child".into()));
    // End-prefix mappings fire after the declaring element ends.
    assert!(
        end_ns_after_root,
        "end_prefix_mapping must follow end_element"
    );
}

/* ---------------- final-chunk semantics and errors ---------------- */

#[test]
fn feed_emits_events_incrementally_and_final_emits_end_document() {
    let (events, h) = collector();
    let mut parser = SaxParser::new(h).expect("create parser");

    // Events from the bytes already fed fire immediately, before the
    // document is finished.
    parser.feed(b"<r>hi").unwrap();
    {
        let seen = events.borrow();
        assert_eq!(seen[0], Event::StartDocument);
        assert_eq!(seen[1], Event::Start("r".into(), vec![]));
        assert_eq!(text_of(&seen), "hi");
        assert!(!seen.contains(&Event::EndDocument));
        assert!(!seen.contains(&Event::End("r".into())));
    }

    parser.feed(b"</r>").unwrap();
    {
        let seen = events.borrow();
        assert!(seen.contains(&Event::End("r".into())));
        assert!(
            !seen.contains(&Event::EndDocument),
            "end_document must wait for the final chunk"
        );
    }

    // `finish` feeds the empty final chunk.
    parser.finish().unwrap();
    let seen = events.borrow();
    assert_eq!(*seen.last().unwrap(), Event::EndDocument);
    assert_eq!(seen.iter().filter(|e| **e == Event::EndDocument).count(), 1);
    assert_eq!(
        seen.iter().filter(|e| **e == Event::StartDocument).count(),
        1
    );
}

#[test]
fn empty_final_chunk_and_drop_semantics() {
    // A complete document fed non-final, then an empty final chunk.
    let (res, events) = parse_chunks(&[b"<r/>", b""]);
    assert_eq!(res, Ok(()));
    assert_eq!(
        events,
        vec![
            Event::StartDocument,
            Event::Start("r".into(), vec![]),
            Event::End("r".into()),
            Event::EndDocument,
        ]
    );

    // `finish()` after the same non-final feed.
    let (res, events) = parse_chunks_then_finish(&[b"<r/>"]);
    assert_eq!(res, Ok(()));
    assert_eq!(
        events,
        vec![
            Event::StartDocument,
            Event::Start("r".into(), vec![]),
            Event::End("r".into()),
            Event::EndDocument,
        ]
    );

    // Truncated document: no error until the final flag is supplied.
    let (events, h) = collector();
    let mut parser = SaxParser::new(h).expect("create parser");
    parser
        .feed(b"<broken>")
        .expect("non-final feed cannot know yet");
    assert!(!events
        .borrow()
        .iter()
        .any(|e| matches!(e, Event::Error(_, _, _))));
    let err = parser.finish().unwrap_err();
    assert_eq!(err, Error::Parse);
    let seen = events.borrow();
    let error_event = seen
        .iter()
        .find_map(|e| match e {
            Event::Error(m, l, c) => Some((m.clone(), *l, *c)),
            _ => None,
        })
        .expect("error callback must fire on truncated document");
    assert!(
        error_event.0.contains("Unterminated"),
        "diagnostic: {}",
        error_event.0
    );
    assert!(error_event.1 >= 1 && error_event.2 >= 1);
    assert!(!seen.contains(&Event::EndDocument));
    assert_eq!(
        sax::last_error().map(|e| e.message),
        Some(error_event.0),
        "last_error mirrors the error callback"
    );

    // Dropping an unfinished (truncated) parser cancels quietly: no
    // error callback, no panic, engine resources freed. Repeat to
    // exercise the drop path.
    for _ in 0..100 {
        let (events, h) = collector();
        let mut parser = SaxParser::new(h).expect("create parser");
        parser.feed(b"<r><open").unwrap();
        drop(parser);
        assert!(!events
            .borrow()
            .iter()
            .any(|e| matches!(e, Event::Error(_, _, _) | Event::EndDocument)));
    }
}

#[test]
fn empty_stream_yields_only_document_bookends() {
    // The engine's chunk-feed state machine accepts an empty stream
    // and emits start_document/end_document without any element; a
    // caller that requires a root element checks for one. (The
    // one-shot `sax::parse` wrapper rejects zero-byte input outright,
    // matching `leptris_sax_parse`.)
    let (res, events) = parse_chunks(&[]);
    assert_eq!(res, Ok(()));
    assert_eq!(events, vec![Event::StartDocument, Event::EndDocument]);

    let (res, events) = parse_chunks_then_finish(&[]);
    assert_eq!(res, Ok(()));
    assert_eq!(events, vec![Event::StartDocument, Event::EndDocument]);

    // An empty non-final chunk is a valid no-op before content arrives.
    let (res, events) = parse_chunks(&[b"", b"<r/>", b""]);
    assert_eq!(res, Ok(()));
    assert_eq!(
        events,
        vec![
            Event::StartDocument,
            Event::Start("r".into(), vec![]),
            Event::End("r".into()),
            Event::EndDocument,
        ]
    );
}

#[test]
fn feeding_after_final_and_sticky_error() {
    let (_, h) = collector();
    let mut parser = SaxParser::new(h).expect("create parser");
    parser.feed_final(b"<r/>").unwrap();
    assert_eq!(parser.feed(b""), Err(Error::InvalidArg));
    assert_eq!(parser.feed_final(b" "), Err(Error::InvalidArg));

    // A parse error is sticky: further feeds return the same error
    // without re-entering the engine.
    let (events, h) = collector();
    let mut parser = SaxParser::new(h).expect("create parser");
    assert_eq!(parser.feed_final(b"<a></b>"), Err(Error::Parse));
    let error_count = || {
        events
            .borrow()
            .iter()
            .filter(|e| matches!(e, Event::Error(_, _, _)))
            .count()
    };
    assert_eq!(error_count(), 1);
    assert_eq!(parser.feed(b"<c/>"), Err(Error::Parse));
    assert_eq!(parser.feed_final(b""), Err(Error::Parse));
    assert_eq!(error_count(), 1, "sticky error must not re-run the engine");
}

#[test]
fn malformed_xml_matches_one_shot_diagnostic() {
    for bad in [
        &b"<a><b></a>"[..],
        &b"<a></b>"[..],
        &b"<a attr=oops></a>"[..],
        &b"<a>text"[..],
        &b"<!-- unterminated"[..],
    ] {
        let (one_res, one_events) = parse_one_shot(bad);
        assert_eq!(one_res, Err(Error::Parse));
        let one_err = one_events
            .iter()
            .find_map(|e| match e {
                Event::Error(m, l, c) => Some((m.clone(), *l, *c)),
                _ => None,
            })
            .expect("one-shot error callback fired");
        assert!(!one_err.0.is_empty());

        let chunks: Vec<&[u8]> = bad.chunks(1).collect();
        let (res, events) = parse_chunks(&chunks);
        assert_eq!(
            res,
            Err(Error::Parse),
            "input {:?}",
            String::from_utf8_lossy(bad)
        );
        let err = events
            .iter()
            .find_map(|e| match e {
                Event::Error(m, l, c) => Some((m.clone(), *l, *c)),
                _ => None,
            })
            .expect("chunked error callback fired");
        assert_eq!(err.0, one_err.0, "error message must match one-shot");
        assert_eq!(err.1, one_err.1, "error line must match one-shot");
        assert_eq!(err.2, one_err.2, "error column must match one-shot");
        let last = sax::last_error().expect("last_error recorded");
        assert_eq!(last.message, err.0);
        assert_eq!(last.line, err.1);
        assert_eq!(last.column, err.2);
    }

    // A successful parse clears the thread-local diagnostic.
    let (res, _) = parse_chunks(&[b"<ok/>"]);
    assert_eq!(res, Ok(()));
    assert_eq!(sax::last_error(), None);
}

/* ---------------- panic containment ---------------- */

#[test]
fn callback_panic_is_caught_and_mapped_to_error() {
    let seen: Rc<RefCell<Vec<String>>> = Rc::new(RefCell::new(Vec::new()));
    let s = Rc::clone(&seen);
    let h = Handler {
        start_element: Some(Box::new(move |name, _attrs| {
            s.borrow_mut().push(name.to_string());
            if name == "a" {
                panic!("boom-in-start-element");
            }
        })),
        ..Default::default()
    };
    let mut parser = SaxParser::new(h).expect("create parser");
    let err = parser.feed(b"<a><b/><c/></a>").unwrap_err();
    assert_eq!(err, Error::Parse);
    assert_eq!(
        *seen.borrow(),
        vec!["a".to_string()],
        "events after a panicking callback must be suppressed"
    );
    let diag = sax::last_error().expect("panic diagnostic recorded");
    assert!(
        diag.message.contains("boom-in-start-element"),
        "panic payload lost: {}",
        diag.message
    );
    assert!(diag.message.contains("handler callback panicked"));
    assert_eq!(diag.line, 0);
    assert_eq!(diag.column, 0);
    // Sticky failure, no re-entry, no unwind across the C boundary.
    assert_eq!(parser.feed(b"<d/>"), Err(Error::Parse));
}

#[test]
fn panic_in_characters_and_finish_is_caught() {
    let h = Handler {
        characters: Some(Box::new(|_text| panic!("boom-in-characters"))),
        ..Default::default()
    };
    let mut parser = SaxParser::new(h).expect("create parser");
    assert_eq!(parser.feed(b"<a>text</a>"), Err(Error::Parse));
    assert!(sax::last_error()
        .expect("diagnostic")
        .message
        .contains("boom-in-characters"));

    // A panic during the final feed (end_document) is caught by finish.
    let h = Handler {
        end_document: Some(Box::new(|| panic!("boom-in-end-document"))),
        ..Default::default()
    };
    let mut parser = SaxParser::new(h).expect("create parser");
    parser.feed(b"<a/>").unwrap();
    assert_eq!(parser.finish(), Err(Error::Parse));
    assert!(sax::last_error()
        .expect("diagnostic")
        .message
        .contains("boom-in-end-document"));
}

#[test]
fn one_shot_parse_also_contains_callback_panics() {
    let h = Handler {
        start_element: Some(Box::new(|_name, _| panic!("boom-one-shot"))),
        ..Default::default()
    };
    let mut h = h;
    let res = sax::parse(b"<a><b/></a>", &mut h);
    assert_eq!(res, Err(Error::Parse));
    assert!(sax::last_error()
        .expect("diagnostic")
        .message
        .contains("boom-one-shot"));
    // The handler's closures were returned to the caller by `parse`.
    assert!(h.start_element.is_some());
}

/* ---------------- reader adapter and larger feeds ---------------- */

struct ChunkedRead {
    data: Vec<u8>,
    pos: usize,
    max: usize,
    interrupt_once: bool,
    fail_after: Option<usize>,
    reads: usize,
}

impl Read for ChunkedRead {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        self.reads += 1;
        if let Some(limit) = self.fail_after {
            if self.reads > limit {
                return Err(std::io::Error::other("boom"));
            }
        }
        if self.interrupt_once {
            self.interrupt_once = false;
            return Err(std::io::Error::new(
                std::io::ErrorKind::Interrupted,
                "retry",
            ));
        }
        if self.pos >= self.data.len() {
            return Ok(0);
        }
        let n = self.max.min(buf.len()).min(self.data.len() - self.pos);
        buf[..n].copy_from_slice(&self.data[self.pos..self.pos + n]);
        self.pos += n;
        Ok(n)
    }
}

#[test]
fn feed_reader_matches_one_shot_and_maps_io() {
    let (_, one_events) = parse_one_shot(RICH);
    let expected = coalesce(one_events);

    let reader = ChunkedRead {
        data: RICH.to_vec(),
        pos: 0,
        max: 3,
        interrupt_once: true,
        fail_after: None,
        reads: 0,
    };
    let (events, h) = collector();
    let parser = SaxParser::new(h).expect("create parser");
    let res = parser.feed_reader(reader, 5);
    assert_eq!(res, Ok(()));
    let events = events.borrow().clone();
    assert_eq!(coalesce(events), expected);

    // Zero buffer size is rejected.
    let (_, h) = collector();
    let parser = SaxParser::new(h).expect("create parser");
    let reader = ChunkedRead {
        data: RICH.to_vec(),
        pos: 0,
        max: 3,
        interrupt_once: false,
        fail_after: None,
        reads: 0,
    };
    assert_eq!(parser.feed_reader(reader, 0), Err(Error::InvalidArg));

    // Reader errors map to Error::Io.
    let (_, h) = collector();
    let parser = SaxParser::new(h).expect("create parser");
    let reader = ChunkedRead {
        data: RICH.to_vec(),
        pos: 0,
        max: 3,
        interrupt_once: false,
        fail_after: Some(2),
        reads: 0,
    };
    assert_eq!(parser.feed_reader(reader, 5), Err(Error::Io));
}

#[test]
fn large_document_streams_in_small_chunks() {
    const N: usize = 1500;
    let mut doc = String::from("<records>");
    let mut expected_text = String::new();
    for i in 0..N {
        let text = format!("record-{i}-é");
        doc.push_str(&format!(
            "<rec id=\"{i}\" kind=\"k{i}\"><name>{text}</name><empty/></rec>"
        ));
        expected_text.push_str(&text);
    }
    doc.push_str("</records>");
    let xml = doc.as_bytes();

    let (one_res, one_events) = parse_one_shot(xml);
    assert_eq!(one_res, Ok(()));
    let expected_events = coalesce(one_events);

    let state = Rc::new(RefCell::new(Counts::default()));
    let mut h = Handler::default();
    let s = Rc::clone(&state);
    h.start_element = Some(Box::new(move |name, attrs| {
        let mut st = s.borrow_mut();
        if name == "rec" {
            assert_eq!(attrs.len(), 2);
            st.count += 1;
            st.in_name = false;
        } else if name == "name" {
            st.in_name = true;
        }
    }));
    let s = Rc::clone(&state);
    h.end_element = Some(Box::new(move |name| {
        if name == "name" {
            s.borrow_mut().in_name = false;
        }
    }));
    let s = Rc::clone(&state);
    h.characters = Some(Box::new(move |chunk| {
        let mut st = s.borrow_mut();
        if st.in_name {
            st.text.push_str(chunk);
        }
    }));
    // Feed in 64-byte chunks and finish with an empty final chunk.
    let mut parser = SaxParser::new(h).expect("create parser");
    for chunk in xml.chunks(64) {
        parser.feed(chunk).unwrap();
    }
    parser.finish().unwrap();
    {
        let st = state.borrow();
        assert_eq!(st.count, N);
        assert_eq!(st.text, expected_text);
    }

    // Same size, single final feed, matches one-shot events.
    let (res, events) = parse_chunks(&[xml]);
    assert_eq!(res, Ok(()));
    assert_eq!(coalesce(events), expected_events);

    // And via the reader adapter with a 1024-byte buffer.
    let reader = ChunkedRead {
        data: xml.to_vec(),
        pos: 0,
        max: 256,
        interrupt_once: false,
        fail_after: None,
        reads: 0,
    };
    let (events, h) = collector();
    let parser = SaxParser::new(h).expect("create parser");
    parser
        .feed_reader(reader, 1024)
        .expect("stream from reader");
    assert_eq!(coalesce(events.borrow().clone()), expected_events);
}

#[derive(Default)]
struct Counts {
    count: usize,
    in_name: bool,
    text: String,
}

/* ---------------- streaming throughput benchmark ---------------- */

fn bench_min<F: FnMut()>(rounds: u32, iters: u32, mut f: F) -> f64 {
    let mut best = f64::INFINITY;
    for _ in 0..rounds {
        let start = std::time::Instant::now();
        for _ in 0..iters {
            f();
        }
        let secs = start.elapsed().as_secs_f64() / f64::from(iters);
        if secs < best {
            best = secs;
        }
    }
    best
}

#[test]
fn streaming_throughput_benchmark() {
    const RECORDS: usize = 4000;
    const CHUNK: usize = 16 * 1024;
    const ROUNDS: u32 = 3;
    const ITERS: u32 = 2;

    let mut xml = String::from("<records>");
    for i in 0..RECORDS {
        xml.push_str(&format!(
            "<rec id=\"{i}\"><name>Name {i} &amp; more</name><qty>{i}</qty>\
             <desc>description text for item number {i} with &lt;markup&gt; entities</desc></rec>"
        ));
    }
    xml.push_str("</records>");
    let bytes = xml.as_bytes();
    let mb = bytes.len() as f64 / (1024.0 * 1024.0);

    // The handler state is O(1) and the input is fed in 16 KiB chunks,
    // so retained memory is bounded by chunk size + nesting depth, not
    // document length; event counts verify both paths consumed every
    // record identically.
    let run_one_shot = || -> usize {
        let seen = Rc::new(Cell::new(0usize));
        let s = Rc::clone(&seen);
        let text = Rc::new(Cell::new(0usize));
        let t = Rc::clone(&text);
        let mut h = Handler::default();
        h.start_element = Some(Box::new(move |_, attrs| {
            s.set(s.get() + 1 + attrs.len());
        }));
        h.characters = Some(Box::new(move |chunk| {
            t.set(t.get() + chunk.len());
        }));
        sax::parse(bytes, &mut h).expect("one-shot parse");
        seen.get() + text.get()
    };
    let run_chunked = || -> usize {
        let seen = Rc::new(Cell::new(0usize));
        let s = Rc::clone(&seen);
        let text = Rc::new(Cell::new(0usize));
        let t = Rc::clone(&text);
        let mut h = Handler::default();
        h.start_element = Some(Box::new(move |_, attrs| {
            s.set(s.get() + 1 + attrs.len());
        }));
        h.characters = Some(Box::new(move |chunk| {
            t.set(t.get() + chunk.len());
        }));
        let mut parser = SaxParser::new(h).expect("create parser");
        for chunk in bytes.chunks(CHUNK) {
            parser.feed(chunk).expect("feed");
        }
        parser.finish().expect("finish");
        seen.get() + text.get()
    };

    let expected = run_one_shot();
    assert_eq!(run_chunked(), expected);
    assert!(expected > RECORDS);

    let one_shot_secs = bench_min(ROUNDS, ITERS, || {
        std::hint::black_box(run_one_shot());
    });
    let chunked_secs = bench_min(ROUNDS, ITERS, || {
        std::hint::black_box(run_chunked());
    });
    eprintln!(
        "sax chunk-feed bench: {:.2} MiB in {} x {}-byte chunks | one-shot {:.2} ms ({:.1} MiB/s) | chunked {:.2} ms ({:.1} MiB/s, {:.2}x)",
        mb,
        bytes.len().div_ceil(CHUNK),
        CHUNK,
        one_shot_secs * 1e3,
        mb / one_shot_secs,
        chunked_secs * 1e3,
        mb / chunked_secs,
        chunked_secs / one_shot_secs,
    );
}
