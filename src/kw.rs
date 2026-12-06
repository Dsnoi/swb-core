//! Keyword interning and the upstream `abilities.py` name tables.

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

use crate::str_enum;

str_enum!(AbilityKeyword {
    Combo = "连击",
    Cooperation = "协作",
    Spellboost = "魔力增幅",
    EarthRite = "土之秘术",
    EarthSigil = "土之印",
    Clue = "证据",
    Overflow = "觉醒",
    Necromancy = "死灵术",
    Reanimate = "亡者召还",
    Storm = "疾驰",
    Rush = "突进",
    Ward = "守护",
    Bane = "必杀",
    Ambush = "潜行",
    Drain = "吸血",
    Countdown = "倒数",
    Intimidate = "威慑",
    Aura = "灵气",
    Barrier = "屏障",
    Invocation = "瞬念召唤",
    Fanfare = "入场曲",
    LastWords = "谢幕曲",
    OnEvolve = "进化时",
    OnSuperEvolve = "超进化时",
    OnAttack = "攻击时",
    OnClash = "交战时",
    Enhance = "爆能强化",
    Accelerate = "激奏",
    Crystallize = "结晶",
    Choose = "模式",
    Fusion = "融合",
    Activate = "策动",
    Emblem = "纹章",
    Faith = "信仰",
    UnionBurst = "奥义",
});

impl AbilityKeyword {
    #[inline]
    pub fn bit(self) -> u64 {
        1u64 << (self as u32)
    }
}

/// `ABILITY_NAME_MAP` aliases (besides each keyword's own value).
const ALIASES: &[(&str, AbilityKeyword)] = &[
    ("魔力增幅时", AbilityKeyword::Spellboost),
    ("唤灵", AbilityKeyword::Necromancy),
    ("毁灭", AbilityKeyword::Bane),
    ("虹吸", AbilityKeyword::Drain),
    ("吟唱", AbilityKeyword::Countdown),
    ("无敌", AbilityKeyword::Aura),
    ("光纹", AbilityKeyword::Aura),
    ("光紋", AbilityKeyword::Aura),
    ("障壁", AbilityKeyword::Barrier),
    ("启动", AbilityKeyword::Activate),
    ("解放奥义", AbilityKeyword::UnionBurst),
];

pub fn ability_from_name(name: &str) -> Option<AbilityKeyword> {
    if let Some(k) = AbilityKeyword::from_str_opt(name) {
        return Some(k);
    }
    ALIASES.iter().find(|(n, _)| *n == name).map(|(_, k)| *k)
}

/// `normalize_keyword_name(name)` (non-strict).
pub fn normalize_name(name: &str) -> &str {
    match ability_from_name(name) {
        Some(k) => k.as_str(),
        None => name,
    }
}

// Runtime unit keywords (`RUNTIME_UNIT_KEYWORDS`), as bit positions.
str_enum!(Rt {
    Storm = "疾驰",
    Rush = "突进",
    Ward = "守护",
    Bane = "必杀",
    Ambush = "潜行",
    Drain = "吸血",
    Barrier = "屏障",
    Intimidate = "威慑",
    Aura = "灵气",
});

impl Rt {
    #[inline]
    pub fn bit(self) -> u16 {
        1u16 << (self as u16)
    }
    pub fn from_name_normalized(name: &str) -> Option<Rt> {
        Rt::from_str_opt(normalize_name(name))
    }
}

pub type RtMask = u16;

pub fn rt_names_sorted(mask: RtMask) -> Vec<&'static str> {
    let mut v: Vec<&'static str> = Rt::ALL
        .iter()
        .filter(|k| mask & k.bit() != 0)
        .map(|k| k.as_str())
        .collect();
    v.sort();
    v
}

/// Interned keyword string id (any string, normalized or not).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Kw(pub u16);

struct Interner {
    names: Vec<&'static str>,
    ids: HashMap<&'static str, u16>,
}

fn interner() -> &'static Mutex<Interner> {
    static I: OnceLock<Mutex<Interner>> = OnceLock::new();
    I.get_or_init(|| Mutex::new(Interner { names: Vec::new(), ids: HashMap::new() }))
}

impl Kw {
    pub fn intern(name: &str) -> Kw {
        let mut g = interner().lock().unwrap();
        if let Some(&id) = g.ids.get(name) {
            return Kw(id);
        }
        let leaked: &'static str = Box::leak(name.to_string().into_boxed_str());
        let id = g.names.len() as u16;
        g.names.push(leaked);
        g.ids.insert(leaked, id);
        Kw(id)
    }
    pub fn name(self) -> &'static str {
        interner().lock().unwrap().names[self.0 as usize]
    }
}

impl<'de> serde::Deserialize<'de> for Kw {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let s: std::borrow::Cow<'de, str> = serde::Deserialize::deserialize(d)?;
        Ok(Kw::intern(&s))
    }
}
