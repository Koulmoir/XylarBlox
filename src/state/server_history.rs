use crate::localization::tr_format;
use gtk::glib;
use serde::{Deserialize, Serialize};

const MAX_REMEMBERED_GAMES: usize = 50;
const MAX_REMEMBERED_SERVERS_PER_GAME: usize = 20;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct JoinedServer {
    pub job_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub address: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub location: Option<String>,
    pub joined_at: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlayedGame {
    pub place_id: u64,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
    #[serde(default, skip_serializing_if = "is_default")]
    pub pinned: bool,
    #[serde(default, skip_serializing_if = "is_default")]
    pub playtime_seconds: u64,
    pub servers: Vec<JoinedServer>,
}

fn is_default<T: Default + PartialEq>(value: &T) -> bool {
    *value == T::default()
}

impl PlayedGame {
    pub fn title(&self) -> String {
        if self.name.is_empty() {
            tr_format!("Place {number}", number = self.place_id)
        } else {
            self.name.clone()
        }
    }

    pub fn last_played_at(&self) -> Option<i64> {
        self.servers.first().map(|server| server.joined_at)
    }
}

#[derive(Debug, Default, Clone, PartialEq, Eq, glib::Boxed, Serialize, Deserialize)]
#[boxed_type(name = "XylarBloxServerHistory")]
#[serde(transparent)]
pub struct ServerHistory(pub Vec<PlayedGame>);

impl ServerHistory {
    pub fn with_join(&self, place_id: u64, mut server: JoinedServer) -> Self {
        let mut games = self.0.clone();
        let mut game = match games.iter().position(|game| game.place_id == place_id) {
            Some(position) => games.remove(position),
            None => PlayedGame {
                place_id,
                name: String::new(),
                pinned: false,
                playtime_seconds: 0,
                servers: Vec::new(),
            },
        };

        if let Some(position) = game
            .servers
            .iter()
            .position(|joined| joined.job_id == server.job_id)
        {
            let earlier_join = game.servers.remove(position);
            server.location = server.location.or(earlier_join.location);
            server.address = server.address.or(earlier_join.address);
        }
        game.servers.insert(0, server);
        game.servers.truncate(MAX_REMEMBERED_SERVERS_PER_GAME);

        games.insert(0, game);
        Self(without_oldest_unpinned(games))
    }

    pub fn with_pinned(&self, place_id: u64, pinned: bool) -> Self {
        self.with_game(place_id, |game| game.pinned = pinned)
    }

    pub fn with_playtime(&self, place_id: u64, seconds: u64) -> Self {
        self.with_game(place_id, |game| {
            game.playtime_seconds = game.playtime_seconds.saturating_add(seconds)
        })
    }

    fn with_game(&self, place_id: u64, change: impl Fn(&mut PlayedGame)) -> Self {
        let mut games = self.0.clone();
        games
            .iter_mut()
            .filter(|game| game.place_id == place_id)
            .for_each(change);
        Self(games)
    }

    pub fn pinned_first(&self) -> impl Iterator<Item = &PlayedGame> {
        let pinned = self.0.iter().filter(|game| game.pinned);
        let others = self.0.iter().filter(|game| !game.pinned);
        pinned.chain(others)
    }

    pub fn with_game_name(&self, place_id: u64, name: &str) -> Self {
        self.with_game(place_id, |game| game.name = name.to_owned())
    }

    pub fn with_location(&self, job_id: &str, location: &str) -> Self {
        let mut games = self.0.clone();
        let servers = games.iter_mut().flat_map(|game| game.servers.iter_mut());
        for server in servers.filter(|server| server.job_id == job_id && server.location.is_none())
        {
            server.location = Some(location.to_owned());
        }
        Self(games)
    }

    pub fn with_only_pins(&self) -> Self {
        Self(
            self.0
                .iter()
                .filter(|game| game.pinned)
                .map(|game| PlayedGame {
                    playtime_seconds: 0,
                    servers: Vec::new(),
                    ..game.clone()
                })
                .collect(),
        )
    }

    pub fn has_something_to_forget(&self) -> bool {
        self.0
            .iter()
            .any(|game| !game.pinned || !game.servers.is_empty() || game.playtime_seconds > 0)
    }

    pub fn without_game(&self, place_id: u64) -> Self {
        Self(
            self.0
                .iter()
                .filter(|game| game.place_id != place_id)
                .cloned()
                .collect(),
        )
    }

    pub fn name_of(&self, place_id: u64) -> Option<&str> {
        self.0
            .iter()
            .find(|game| game.place_id == place_id)
            .map(|game| game.name.as_str())
            .filter(|name| !name.is_empty())
    }
}

fn without_oldest_unpinned(games: Vec<PlayedGame>) -> Vec<PlayedGame> {
    let mut unpinned = 0;
    games
        .into_iter()
        .filter(|game| {
            unpinned += usize::from(!game.pinned);
            game.pinned || unpinned <= MAX_REMEMBERED_GAMES
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn joined(history: ServerHistory, place_id: u64) -> ServerHistory {
        let server = JoinedServer {
            job_id: format!("job-{place_id}"),
            address: None,
            location: None,
            joined_at: place_id as i64,
        };
        history.with_join(place_id, server)
    }

    fn place_ids<'a>(games: impl Iterator<Item = &'a PlayedGame>) -> Vec<u64> {
        games.map(|game| game.place_id).collect()
    }

    #[test]
    fn pinned_games_come_first_and_are_never_dropped() {
        let mut history = joined(ServerHistory::default(), 1).with_pinned(1, true);
        for place_id in 2..=MAX_REMEMBERED_GAMES as u64 + 5 {
            history = joined(history, place_id);
        }

        assert_eq!(history.0.len(), MAX_REMEMBERED_GAMES + 1);
        assert_eq!(place_ids(history.pinned_first())[..2], [1, 55]);
        assert!(!place_ids(history.0.iter()).contains(&2));
    }

    #[test]
    fn joining_again_keeps_the_pin_and_the_time_played() {
        let history = joined(ServerHistory::default(), 1)
            .with_pinned(1, true)
            .with_playtime(1, 90)
            .with_playtime(1, 30);
        let game = &joined(history, 1).0[0];

        assert!(game.pinned);
        assert_eq!(game.playtime_seconds, 120);
    }

    #[test]
    fn forgetting_keeps_only_the_pins_themselves() {
        let history = joined(joined(ServerHistory::default(), 1), 2)
            .with_pinned(1, true)
            .with_game_name(1, "Pinned")
            .with_playtime(1, 60);
        let forgotten = history.with_only_pins();

        assert!(history.has_something_to_forget());
        assert!(!forgotten.has_something_to_forget());
        assert_eq!(place_ids(forgotten.0.iter()), [1]);
        assert_eq!(forgotten.name_of(1), Some("Pinned"));
        assert!(forgotten.0[0].servers.is_empty());
    }

    #[test]
    fn reads_a_history_from_before_pins_existed() {
        let saved = r#"[{"place_id":7,"servers":[{"job_id":"a","joined_at":5}]}]"#;
        let history: ServerHistory = serde_json::from_str(saved).unwrap();

        assert!(!history.0[0].pinned);
        assert_eq!(serde_json::to_string(&history).unwrap(), saved);
    }
}
