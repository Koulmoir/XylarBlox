use super::Session;
use super::request::{escaped, get, post};
use super::thumbnails::{self, Thumbnail};
use crate::state::{Friendship, Person, Presence, RobloxPeople};
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::HashMap;

const MOST_SHOWN_FRIENDS: usize = 100;
const MOST_PRESENCES_AT_ONCE: usize = 50;
const MOST_NAMES_AT_ONCE: usize = 100;

#[derive(Deserialize)]
struct Listing<T> {
    data: Vec<T>,
}

#[derive(Deserialize)]
struct Id {
    id: u64,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct User {
    id: u64,
    name: String,
    #[serde(default)]
    display_name: String,
    #[serde(default)]
    has_verified_badge: bool,
}

#[derive(Deserialize)]
struct Currency {
    robux: u64,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Presences {
    user_presences: Vec<UserPresence>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct UserPresence {
    user_id: u64,
    user_presence_type: u8,
    #[serde(default)]
    last_location: Option<String>,
    #[serde(default)]
    place_id: Option<u64>,
    #[serde(default)]
    game_id: Option<String>,
}

#[derive(Deserialize)]
struct FriendshipStatus {
    id: u64,
    status: String,
}

#[derive(Clone, Copy)]
pub enum Change {
    SendRequest,
    Accept,
    Decline,
    Unfriend,
}

impl Change {
    fn action(self) -> &'static str {
        match self {
            Self::SendRequest => "request-friendship",
            Self::Accept => "accept-friend-request",
            Self::Decline => "decline-friend-request",
            Self::Unfriend => "unfriend",
        }
    }
}

pub fn load(session: &Session) -> anyhow::Result<RobloxPeople> {
    let me: User = get(Some(session), "users", "v1/users/authenticated")?;
    let friends: Listing<Id> = get(
        Some(session),
        "friends",
        &format!("v1/users/{}/friends", me.id),
    )?;
    let requests = get::<Listing<Id>>(Some(session), "friends", "v1/my/friends/requests?limit=25")
        .unwrap_or_else(|error| {
            eprintln!("Couldn't get the friend requests: {error:#}");
            Listing { data: Vec::new() }
        });
    let robux = get::<Currency>(
        Some(session),
        "economy",
        &format!("v1/users/{}/currency", me.id),
    )
    .map(|currency| currency.robux)
    .inspect_err(|error| eprintln!("Couldn't get the Robux balance: {error:#}"))
    .ok();

    let friend_ids: Vec<u64> = friends.data.into_iter().map(|friend| friend.id).collect();
    let mut presences = presences(session, &friend_ids);
    let mut shown_ids = friend_ids.clone();
    shown_ids.sort_by_key(|id| match presences.get(id) {
        Some(Presence::Playing { .. }) => 0,
        Some(presence) if presence.is_online() => 1,
        _ => 2,
    });
    shown_ids.truncate(MOST_SHOWN_FRIENDS);

    let mut friends = people(&shown_ids, Friendship::Friend)?;
    for friend in &mut friends {
        friend.presence = presences.remove(&friend.id).unwrap_or_default();
    }
    let request_ids: Vec<u64> = requests.data.into_iter().map(|person| person.id).collect();
    let requests = people(&request_ids, Friendship::RequestReceived)?;
    let me = people(&[me.id], Friendship::Stranger)?
        .into_iter()
        .next()
        .unwrap_or_else(|| person(me, Friendship::Stranger));

    Ok(RobloxPeople {
        me,
        robux,
        friend_count: friend_ids.len(),
        friends,
        requests,
    })
}

pub fn authenticated_name(session: &Session) -> anyhow::Result<String> {
    let user: User = get(Some(session), "users", "v1/users/authenticated")?;
    Ok(user.name)
}

pub fn headshot_for_username(username: &str) -> anyhow::Result<Option<String>> {
    let users: Listing<User> = post(
        None,
        "users",
        "v1/usernames/users",
        &json!({ "usernames": [username], "excludeBannedUsers": true }),
    )?;
    let user = users
        .data
        .into_iter()
        .find(|user| user.name.eq_ignore_ascii_case(username));
    Ok(user.and_then(|user| thumbnails::urls(Thumbnail::Headshot, &[user.id]).remove(&user.id)))
}

pub fn search(session: &Session, my_id: u64, text: &str) -> anyhow::Result<Vec<Person>> {
    let found: Listing<User> = get(
        None,
        "users",
        &format!("v1/users/search?keyword={}&limit=25", escaped(text)),
    )?;
    let ids: Vec<String> = found.data.iter().map(|user| user.id.to_string()).collect();
    let statuses: Listing<FriendshipStatus> = get(
        Some(session),
        "friends",
        &format!(
            "v1/users/{my_id}/friends/statuses?userIds={}",
            ids.join(",")
        ),
    )?;
    let statuses: HashMap<u64, Friendship> = statuses
        .data
        .into_iter()
        .map(|status| (status.id, friendship_named(&status.status)))
        .collect();
    let people = found
        .data
        .into_iter()
        .filter(|user| user.id != my_id)
        .map(|user| {
            let friendship = statuses.get(&user.id).copied().unwrap_or_default();
            person(user, friendship)
        })
        .collect();
    Ok(with_pictures(people))
}

pub fn change(session: &Session, person_id: u64, change: Change) -> anyhow::Result<()> {
    let body = match change {
        Change::SendRequest => json!({ "friendshipOriginSourceType": 0 }),
        _ => json!({}),
    };
    post::<Value>(
        Some(session),
        "friends",
        &format!("v1/users/{person_id}/{}", change.action()),
        &body,
    )
    .map(drop)
}

fn friendship_named(status: &str) -> Friendship {
    match status {
        "Friends" => Friendship::Friend,
        "RequestSent" => Friendship::RequestSent,
        "RequestReceived" => Friendship::RequestReceived,
        _ => Friendship::Stranger,
    }
}

fn presences(session: &Session, ids: &[u64]) -> HashMap<u64, Presence> {
    let mut presences = HashMap::new();
    for ids in ids.chunks(MOST_PRESENCES_AT_ONCE) {
        let answer = post::<Presences>(
            Some(session),
            "presence",
            "v1/presence/users",
            &json!({ "userIds": ids }),
        );
        match answer {
            Ok(answer) => presences.extend(
                answer
                    .user_presences
                    .into_iter()
                    .map(|presence| (presence.user_id, presence_of(presence))),
            ),
            Err(error) => {
                eprintln!("Couldn't see who is online: {error:#}");
                break;
            }
        }
    }
    presences
}

fn presence_of(presence: UserPresence) -> Presence {
    match presence.user_presence_type {
        1 => Presence::Online,
        2 => Presence::Playing {
            game: presence.last_location.unwrap_or_default(),
            place_id: presence.place_id,
            job_id: presence.game_id,
        },
        3 => Presence::InStudio,
        _ => Presence::Offline,
    }
}

fn people(ids: &[u64], friendship: Friendship) -> anyhow::Result<Vec<Person>> {
    let mut users = HashMap::new();
    for ids in ids.chunks(MOST_NAMES_AT_ONCE) {
        let listing: Listing<User> = post(
            None,
            "users",
            "v1/users",
            &json!({ "userIds": ids, "excludeBannedUsers": false }),
        )?;
        users.extend(listing.data.into_iter().map(|user| (user.id, user)));
    }
    let people = ids
        .iter()
        .filter_map(|id| users.remove(id))
        .map(|user| person(user, friendship))
        .collect();
    Ok(with_pictures(people))
}

fn person(user: User, friendship: Friendship) -> Person {
    Person {
        id: user.id,
        display_name: if user.display_name.is_empty() {
            user.name.clone()
        } else {
            user.display_name
        },
        name: user.name,
        is_verified: user.has_verified_badge,
        friendship,
        ..Person::default()
    }
}

fn with_pictures(mut people: Vec<Person>) -> Vec<Person> {
    let ids: Vec<u64> = people.iter().map(|person| person.id).collect();
    let mut headshots = thumbnails::urls(Thumbnail::Headshot, &ids);
    let mut avatars = thumbnails::urls(Thumbnail::Avatar, &ids);
    for person in &mut people {
        person.headshot_url = headshots.remove(&person.id).unwrap_or_default();
        person.avatar_url = avatars.remove(&person.id).unwrap_or_default();
    }
    people
}
