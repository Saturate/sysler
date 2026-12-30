use std::collections::HashSet;

use io_webdav::server::{body::WebdavPropSelection, name::WebdavPropName};

use super::DavError;

pub const LARGEST_BODY: usize = 128 * 1024;
const MOST_TAGS: usize = 2_500;
const MOST_NAMESPACES: usize = 200;
const MOST_TAGS_TIMES_NAMESPACES: usize = 40_000;
const LONGEST_NAMESPACE: usize = 200;
const MOST_PROPERTIES: usize = 100;
const LONGEST_NAMES_TOGETHER: usize = 8 * 1024;
const DECLARATION: &str = "xmlns";

pub struct ModestBody<'a>(&'a [u8]);

impl<'a> ModestBody<'a> {
    pub fn new(body: &'a [u8]) -> Result<Self, DavError> {
        let text = str::from_utf8(body)
            .map_err(|_| DavError::Unreadable("the request is not UTF-8".to_owned()))?;
        let mut namespaces = text.split(DECLARATION).skip(1);
        let tags = text.matches('<').count();
        let declared = text.matches(DECLARATION).count();
        let is_modest = tags <= MOST_TAGS
            && declared <= MOST_NAMESPACES
            && tags * declared <= MOST_TAGS_TIMES_NAMESPACES
            && namespaces.all(declares_a_short_namespace);
        if is_modest {
            Ok(Self(body))
        } else {
            Err(DavError::TooLarge)
        }
    }

    pub fn bytes(&self) -> &'a [u8] {
        self.0
    }
}

fn declares_a_short_namespace(after_xmlns: &str) -> bool {
    let is_quote = |letter| matches!(letter, '"' | '\'');
    let Some(opening) = after_xmlns.find(is_quote) else {
        return false;
    };
    let (prefix, quoted) = after_xmlns.split_at(opening);
    let is_plain = prefix.chars().all(|letter| {
        letter.is_ascii_alphanumeric()
            || letter.is_ascii_whitespace()
            || matches!(letter, ':' | '=' | '-' | '_' | '.')
    });
    let mut letters = quoted.chars();
    let quote = letters.next();
    let namespace = letters.take_while(|letter| Some(*letter) != quote);
    is_plain && namespace.take(LONGEST_NAMESPACE + 1).count() <= LONGEST_NAMESPACE
}

pub enum Asked {
    Everything(Vec<WebdavPropName>),
    NamesOnly,
    ByName(Vec<WebdavPropName>),
}

impl TryFrom<WebdavPropSelection> for Asked {
    type Error = DavError;

    fn try_from(selection: WebdavPropSelection) -> Result<Self, DavError> {
        Ok(match selection {
            WebdavPropSelection::AllProp(more) => Self::Everything(each_once(more)?),
            WebdavPropSelection::PropName => Self::NamesOnly,
            WebdavPropSelection::Prop(names) => Self::ByName(each_once(names)?),
        })
    }
}

fn each_once(mut names: Vec<WebdavPropName>) -> Result<Vec<WebdavPropName>, DavError> {
    let mut seen = HashSet::new();
    names.retain(|name| seen.insert(name.clone()));
    let length: usize = names
        .iter()
        .map(|name| name.ns().len() + name.local().len())
        .sum();
    if names.len() > MOST_PROPERTIES || length > LONGEST_NAMES_TOGETHER {
        return Err(DavError::TooLarge);
    }
    Ok(names)
}
