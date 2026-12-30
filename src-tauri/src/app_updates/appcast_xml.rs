//! Reading a Sparkle appcast. Sparkle lets the version stand as its own
//! element or as an attribute of the enclosure, so both are read.

use neati_core::domain::app_updates::appcast::AppcastItem;
use quick_xml::events::{BytesStart, Event};
use quick_xml::Reader;

/// Feeds keep years of releases; the newest are near the top.
const MAX_ITEMS: usize = 500;

/// `None` when it is not an appcast.
pub fn parse(xml: &[u8]) -> Option<Vec<AppcastItem>> {
    let mut reader = Reader::from_reader(xml);
    let mut items = Vec::new();
    let mut item: Option<AppcastItem> = None;
    let mut field: Option<String> = None;
    let mut text = String::new();
    let mut buffer = Vec::new();
    let mut is_feed = false;
    loop {
        match reader.read_event_into(&mut buffer).ok()? {
            Event::Start(tag) => {
                let name = tag.name().as_ref().to_string();
                is_feed |= name == "rss";
                if name == "item" {
                    item = Some(AppcastItem::default());
                } else if let Some(item) = item.as_mut() {
                    enclosure(&tag, &name, item);
                    text.clear();
                    field = Some(name);
                }
            }
            Event::Empty(tag) => {
                let name = tag.name().as_ref().to_string();
                if let Some(item) = item.as_mut() {
                    enclosure(&tag, &name, item);
                }
            }
            Event::Text(part) if field.is_some() => {
                text.push_str(&part);
            }
            Event::CData(part) if field.is_some() => {
                text.push_str(&part);
            }
            Event::End(tag) => {
                if tag.name().as_ref() == "item" {
                    items.extend(item.take());
                    if items.len() >= MAX_ITEMS {
                        break;
                    }
                } else if let (Some(item), Some(name)) = (item.as_mut(), field.take()) {
                    if name == tag.name().as_ref() {
                        set(item, &name, text.trim());
                    }
                }
            }
            Event::Eof => break,
            _ => {}
        }
        buffer.clear();
    }
    is_feed.then_some(items)
}

fn enclosure(tag: &BytesStart, name: &str, item: &mut AppcastItem) {
    if name != "enclosure" {
        return;
    }
    for attribute in tag.attributes().flatten() {
        let value = attribute.value;
        set(item, attribute.key.as_ref(), value.trim());
    }
}

/// The first statement of a value wins: an element and an attribute that
/// disagree are a mistake in the feed, and Sparkle prefers the element.
fn set(item: &mut AppcastItem, name: &str, value: &str) {
    let place = match name {
        "sparkle:version" => &mut item.build,
        "sparkle:shortVersionString" => &mut item.short,
        "sparkle:minimumSystemVersion" => &mut item.minimum_macos,
        "sparkle:maximumSystemVersion" => &mut item.maximum_macos,
        "sparkle:channel" => &mut item.channel,
        "sparkle:os" => &mut item.os,
        _ => return,
    };
    if place.is_none() && !value.is_empty() && value.len() <= 64 {
        *place = Some(value.to_string());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_ways_of_stating_a_version_are_read() {
        let feed = br#"<?xml version="1.0"?><rss xmlns:sparkle="x"><channel><title>App</title>
          <item><title>2.0</title><sparkle:version>200</sparkle:version>
            <sparkle:shortVersionString>2.0</sparkle:shortVersionString>
            <sparkle:minimumSystemVersion>14.0</sparkle:minimumSystemVersion>
            <description><![CDATA[<b>sparkle:version 999</b>]]></description>
            <enclosure url="https://x/y.zip" length="1"/></item>
          <item><sparkle:channel>beta</sparkle:channel>
            <enclosure url="https://x/z.zip" sparkle:version="210" sparkle:shortVersionString="2.1b" sparkle:os="macos"></enclosure></item>
        </channel></rss>"#;
        let items = parse(feed).unwrap();
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].build.as_deref(), Some("200"));
        assert_eq!(items[0].short.as_deref(), Some("2.0"));
        assert_eq!(items[0].minimum_macos.as_deref(), Some("14.0"));
        assert_eq!(items[1].build.as_deref(), Some("210"));
        assert_eq!(items[1].channel.as_deref(), Some("beta"));
    }

    #[test]
    fn a_web_page_is_not_a_feed() {
        assert_eq!(parse(b"<html><body>Not found</body></html>"), None);
        assert_eq!(parse(b""), None);
    }
}
