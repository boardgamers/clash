use crate::resource::ResourceType;
use crate::utils;
use num::Zero;
use serde::{Deserialize, Serialize};
use std::{
    fmt::Display,
    iter::Sum,
    ops::{Add, AddAssign, Mul, SubAssign},
};

#[derive(Default, Clone, Serialize, Deserialize, PartialEq, Eq, Debug, Hash)]
pub struct ResourcePile {
    #[serde(default)]
    #[serde(skip_serializing_if = "u8::is_zero")]
    pub food: u8,
    #[serde(default)]
    #[serde(skip_serializing_if = "u8::is_zero")]
    pub wood: u8,
    #[serde(default)]
    #[serde(skip_serializing_if = "u8::is_zero")]
    pub ore: u8,
    #[serde(default)]
    #[serde(skip_serializing_if = "u8::is_zero")]
    pub ideas: u8,
    #[serde(default)]
    #[serde(skip_serializing_if = "u8::is_zero")]
    pub gold: u8,
    #[serde(default)]
    #[serde(skip_serializing_if = "u8::is_zero")]
    pub mood_tokens: u8,
    #[serde(default)]
    #[serde(skip_serializing_if = "u8::is_zero")]
    pub culture_tokens: u8,
    #[serde(default, skip_serializing_if = "u8::is_zero")]
    pub captives: u8,
}

impl ResourcePile {
    #[must_use]
    pub const fn new(
        food: u8,
        wood: u8,
        ore: u8,
        ideas: u8,
        gold: u8,
        mood_tokens: u8,
        culture_tokens: u8,
    ) -> Self {
        Self {
            food,
            wood,
            ore,
            ideas,
            gold,
            mood_tokens,
            culture_tokens,
            captives: 0,
        }
    }

    #[must_use]
    pub const fn of(resource_type: ResourceType, amount: u8) -> Self {
        let mut p = Self::empty();
        p.add_type(resource_type, amount as i32);
        p
    }

    #[must_use]
    pub fn get(&self, resource_type: &ResourceType) -> u8 {
        match resource_type {
            ResourceType::Captives => self.captives,
            ResourceType::Food => self.food,
            ResourceType::Wood => self.wood,
            ResourceType::Ore => self.ore,
            ResourceType::Ideas => self.ideas,
            ResourceType::Gold => self.gold,
            ResourceType::MoodTokens => self.mood_tokens,
            ResourceType::CultureTokens => self.culture_tokens,
        }
    }

    #[must_use]
    pub fn get_mut(&mut self, resource_type: &ResourceType) -> &mut u8 {
        match resource_type {
            ResourceType::Captives => &mut self.captives,
            ResourceType::Food => &mut self.food,
            ResourceType::Wood => &mut self.wood,
            ResourceType::Ore => &mut self.ore,
            ResourceType::Ideas => &mut self.ideas,
            ResourceType::Gold => &mut self.gold,
            ResourceType::MoodTokens => &mut self.mood_tokens,
            ResourceType::CultureTokens => &mut self.culture_tokens,
        }
    }

    #[must_use]
    pub fn has_at_least(&self, other: &ResourcePile) -> bool {
        self.has_at_least_times(other, 1)
    }

    #[must_use]
    pub fn has_at_least_times(&self, other: &ResourcePile, times: u8) -> bool {
        self.captives >= other.captives * times
            && self.food >= other.food * times
            && self.wood >= other.wood * times
            && self.ore >= other.ore * times
            && self.ideas >= other.ideas * times
            && self.gold >= other.gold * times
            && self.mood_tokens >= other.mood_tokens * times
            && self.culture_tokens >= other.culture_tokens * times
    }

    ///
    /// # Panics
    /// Panics if `resource_type` is `Discount`
    pub const fn add_type(&mut self, resource_type: ResourceType, amount: i32) {
        match resource_type {
            ResourceType::Captives => self.captives = (self.captives as i32 + amount) as u8,
            ResourceType::Food => self.food = (self.food as i32 + amount) as u8,
            ResourceType::Wood => self.wood = (self.wood as i32 + amount) as u8,
            ResourceType::Ore => self.ore = (self.ore as i32 + amount) as u8,
            ResourceType::Ideas => self.ideas = (self.ideas as i32 + amount) as u8,
            ResourceType::Gold => self.gold = (self.gold as i32 + amount) as u8,
            ResourceType::MoodTokens => {
                self.mood_tokens = (self.mood_tokens as i32 + amount) as u8;
            }
            ResourceType::CultureTokens => {
                self.culture_tokens = (self.culture_tokens as i32 + amount) as u8;
            }
        }
    }

    #[must_use]
    pub const fn food(amount: u8) -> Self {
        Self::new(amount, 0, 0, 0, 0, 0, 0)
    }

    #[must_use]
    pub const fn wood(amount: u8) -> Self {
        Self::new(0, amount, 0, 0, 0, 0, 0)
    }

    #[must_use]
    pub const fn ore(amount: u8) -> Self {
        Self::new(0, 0, amount, 0, 0, 0, 0)
    }

    #[must_use]
    pub const fn ideas(amount: u8) -> Self {
        Self::new(0, 0, 0, amount, 0, 0, 0)
    }

    #[must_use]
    pub const fn gold(amount: u8) -> Self {
        Self::new(0, 0, 0, 0, amount, 0, 0)
    }

    #[must_use]
    pub const fn mood_tokens(amount: u8) -> Self {
        Self::new(0, 0, 0, 0, 0, amount, 0)
    }

    #[must_use]
    pub const fn culture_tokens(amount: u8) -> Self {
        Self::new(0, 0, 0, 0, 0, 0, amount)
    }

    #[must_use]
    pub const fn captives(amount: u8) -> Self {
        let mut p = Self::new(0, 0, 0, 0, 0, 0, 0);
        p.captives = amount;
        p
    }

    #[must_use]
    pub const fn empty() -> Self {
        Self::wood(0)
    }

    #[must_use]
    pub fn apply_resource_limit(&mut self, limit: &ResourcePile) -> ResourcePile {
        let mut waste = ResourcePile::empty();
        if self.food > limit.food {
            waste.food = self.food - limit.food;
            self.food = limit.food;
        }
        if self.wood > limit.wood {
            waste.wood = self.wood - limit.wood;
            self.wood = limit.wood;
        }
        if self.ore > limit.ore {
            waste.ore = self.ore - limit.ore;
            self.ore = limit.ore;
        }
        if self.ideas > limit.ideas {
            waste.ideas = self.ideas - limit.ideas;
            self.ideas = limit.ideas;
        }
        if self.gold > limit.gold {
            waste.gold = self.gold - limit.gold;
            self.gold = limit.gold;
        }
        waste
    }

    #[must_use]
    pub fn has_common_resource(&self, other: &Self) -> bool {
        self.captives > 0 && other.captives > 0
            || self.food > 0 && other.food > 0
            || self.wood > 0 && other.wood > 0
            || self.ore > 0 && other.ore > 0
            || self.ideas > 0 && other.ideas > 0
            || self.gold > 0 && other.gold > 0
            || self.mood_tokens > 0 && other.mood_tokens > 0
            || self.culture_tokens > 0 && other.culture_tokens > 0
    }

    #[must_use]
    pub fn amount(&self) -> u8 {
        // Large legitimate exchanges may contain several full resource stacks.
        // The public API returns u8, so saturate rather than wrapping/panicking.
        [
            self.captives,
            self.food,
            self.wood,
            self.ore,
            self.ideas,
            self.gold,
            self.mood_tokens,
            self.culture_tokens,
        ]
        .into_iter()
        .fold(0_u8, u8::saturating_add)
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        *self == Self::empty()
    }

    #[must_use]
    pub fn types(&self) -> std::vec::Vec<ResourceType> {
        let mut types = Vec::new();
        if self.captives > 0 {
            types.push(ResourceType::Captives);
        }
        if self.food > 0 {
            types.push(ResourceType::Food);
        }
        if self.wood > 0 {
            types.push(ResourceType::Wood);
        }
        if self.ore > 0 {
            types.push(ResourceType::Ore);
        }
        if self.ideas > 0 {
            types.push(ResourceType::Ideas);
        }
        if self.gold > 0 {
            types.push(ResourceType::Gold);
        }
        if self.mood_tokens > 0 {
            types.push(ResourceType::MoodTokens);
        }
        if self.culture_tokens > 0 {
            types.push(ResourceType::CultureTokens);
        }
        types
    }

    #[must_use]
    pub fn times(&self, t: u8) -> Self {
        let mut result = ResourcePile::new(
            self.food * t,
            self.wood * t,
            self.ore * t,
            self.ideas * t,
            self.gold * t,
            self.mood_tokens * t,
            self.culture_tokens * t,
        );
        result.captives = self.captives * t;
        result
    }
}

impl AddAssign for ResourcePile {
    fn add_assign(&mut self, rhs: Self) {
        self.captives += rhs.captives;
        self.food += rhs.food;
        self.wood += rhs.wood;
        self.ore += rhs.ore;
        self.ideas += rhs.ideas;
        self.gold += rhs.gold;
        self.mood_tokens += rhs.mood_tokens;
        self.culture_tokens += rhs.culture_tokens;
    }
}

impl Add for ResourcePile {
    type Output = Self;

    fn add(mut self, rhs: Self) -> Self::Output {
        self += rhs;
        self
    }
}

impl SubAssign for ResourcePile {
    fn sub_assign(&mut self, rhs: Self) {
        self.captives = self.captives.saturating_sub(rhs.captives);
        self.food = self.food.saturating_sub(rhs.food);
        self.wood = self.wood.saturating_sub(rhs.wood);
        self.ore = self.ore.saturating_sub(rhs.ore);
        self.ideas = self.ideas.saturating_sub(rhs.ideas);
        self.gold = self.gold - rhs.gold;
        self.mood_tokens = self.mood_tokens.saturating_sub(rhs.mood_tokens);
        self.culture_tokens = self.culture_tokens.saturating_sub(rhs.culture_tokens);
    }
}

impl Mul<u8> for ResourcePile {
    type Output = Self;

    fn mul(self, rhs: u8) -> Self::Output {
        self.times(rhs)
    }
}

impl Sum for ResourcePile {
    fn sum<I: Iterator<Item = Self>>(iter: I) -> Self {
        let mut sum = Self::empty();
        for addend in iter {
            sum += addend;
        }
        sum
    }
}

impl IntoIterator for ResourcePile {
    type Item = (ResourceType, u8);
    type IntoIter = ResourceIntoIterator;

    fn into_iter(self) -> Self::IntoIter {
        ResourceIntoIterator {
            pile: self,
            index: 0,
        }
    }
}

pub struct ResourceIntoIterator {
    pile: ResourcePile,
    index: u8,
}

impl Iterator for ResourceIntoIterator {
    type Item = (ResourceType, u8);

    fn next(&mut self) -> Option<Self::Item> {
        let index = self.index;
        self.index += 1;
        let p = &self.pile;
        match index {
            0 => Some((ResourceType::Food, p.food)),
            1 => Some((ResourceType::Wood, p.wood)),
            2 => Some((ResourceType::Ore, p.ore)),
            3 => Some((ResourceType::Ideas, p.ideas)),
            4 => Some((ResourceType::Gold, p.gold)),
            5 => Some((ResourceType::MoodTokens, p.mood_tokens)),
            6 => Some((ResourceType::CultureTokens, p.culture_tokens)),
            7 => Some((ResourceType::Captives, p.captives)),
            _ => None,
        }
    }
}

impl Display for ResourcePile {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let mut resources = Vec::new();
        if self.captives > 0 {
            resources.push(format!(
                "{} captive{}",
                self.captives,
                if self.captives == 1 { "" } else { "s" }
            ));
        }
        if self.food > 0 {
            resources.push(format!("{} food", self.food));
        }
        if self.wood > 0 {
            resources.push(format!("{} wood", self.wood));
        }
        if self.ore > 0 {
            resources.push(format!("{} ore", self.ore));
        }
        if self.ideas > 0 {
            resources.push(format!(
                "{} {}",
                self.ideas,
                if self.ideas == 1 { "idea" } else { "ideas" }
            ));
        }
        if self.gold > 0 {
            resources.push(format!("{} gold", self.gold));
        }
        if self.mood_tokens > 0 {
            resources.push(format!(
                "{} {}",
                self.mood_tokens,
                if self.mood_tokens == 1 {
                    "mood token"
                } else {
                    "mood tokens"
                }
            ));
        }
        if self.culture_tokens > 0 {
            resources.push(format!(
                "{} {}",
                self.culture_tokens,
                if self.culture_tokens == 1 {
                    "culture token"
                } else {
                    "culture tokens"
                }
            ));
        }
        write!(f, "{}", utils::format_and(&resources, "nothing"))
    }
}

// Used for payments where gold can be used to replace other resources (not tokens)
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct CostWithDiscount {
    pub cost: ResourcePile,
    pub discount: u8,
}

impl CostWithDiscount {
    #[must_use]
    pub fn can_afford(&self, available: &ResourcePile) -> bool {
        let cost = &self.cost;
        let mut resource_deficit = 0;
        if cost.food > available.food {
            resource_deficit += cost.food - available.food;
        }
        if cost.wood > available.wood {
            resource_deficit += cost.wood - available.wood;
        }
        if cost.ore > available.ore {
            resource_deficit += cost.ore - available.ore;
        }
        if cost.ideas > available.ideas {
            resource_deficit += cost.ideas - available.ideas;
        }
        available.gold + self.discount >= cost.gold + resource_deficit
            && available.mood_tokens >= cost.mood_tokens
            && available.culture_tokens >= cost.culture_tokens
            && available.captives >= cost.captives
    }
}

#[cfg(test)]
mod tests {
    use super::ResourcePile;

    fn assert_to_string(resource_pile: &ResourcePile, expected: &str) {
        assert_eq!(
            expected.to_string(),
            resource_pile.to_string(),
            "expected {expected} but found {resource_pile}"
        );
    }

    #[test]
    fn resource_limit_test() {
        let mut resources = ResourcePile::new(3, 6, 9, 9, 0, 10, 6);
        let waste = resources.apply_resource_limit(&ResourcePile::new(7, 5, 7, 10, 3, 7, 6));
        assert_eq!(ResourcePile::new(3, 5, 7, 9, 0, 10, 6), resources);
        assert_eq!(ResourcePile::new(0, 1, 2, 0, 0, 0, 0), waste);
    }

    #[test]
    fn resource_pile_display_test() {
        assert_to_string(&ResourcePile::empty(), "nothing");
        assert_to_string(&ResourcePile::ore(1), "1 ore");
        assert_to_string(&ResourcePile::mood_tokens(2), "2 mood tokens");
        assert_to_string(
            &(ResourcePile::food(3) + ResourcePile::culture_tokens(1)),
            "3 food and 1 culture token",
        );
        assert_to_string(
            &(ResourcePile::ideas(5) + ResourcePile::wood(1) + ResourcePile::gold(10)),
            "1 wood, 5 ideas and 10 gold",
        );
    }
}
