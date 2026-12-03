use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Kind {
    Friend,
    World,
    Avatar,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct EntityId {
    kind: Kind,
    value: String,
}

impl EntityId {
    pub fn parse(value: &str) -> Option<Self> {
        let (prefix, suffix) = value.split_once('_')?;
        let kind = match prefix {
            "usr" => Kind::Friend,
            "wrld" => Kind::World,
            "avtr" => Kind::Avatar,
            _ => return None,
        };
        if suffix.is_empty()
            || !suffix
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
        {
            return None;
        }
        Some(Self {
            kind,
            value: value.to_owned(),
        })
    }

    pub fn kind(&self) -> Kind {
        self.kind
    }

    pub fn as_str(&self) -> &str {
        &self.value
    }
}

impl fmt::Display for EntityId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Observation<T> {
    Unavailable,
    Confirmed(T),
    Previous(T),
}
