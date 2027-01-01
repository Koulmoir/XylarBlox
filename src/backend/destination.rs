pub enum Destination {
    RobloxApp,
    Link(String),
    AnyServer { place_id: u64 },
    Server { place_id: u64, job_id: String },
}

impl Destination {
    pub fn into_uri(self) -> Option<String> {
        match self {
            Self::RobloxApp => None,
            Self::Link(link) => Some(link),
            Self::AnyServer { place_id } => Some(game_uri(place_id, None)),
            Self::Server { place_id, job_id } => Some(game_uri(place_id, Some(&job_id))),
        }
    }
}

pub fn game_uri(place_id: u64, job_id: Option<&str>) -> String {
    let mut uri = format!("roblox://experiences/start?placeId={place_id}");
    if let Some(job_id) = job_id.filter(|job_id| is_job_id(job_id)) {
        uri.push_str(&format!("&gameInstanceId={job_id}"));
    }
    uri
}

fn is_job_id(text: &str) -> bool {
    text.bytes().any(|byte| byte.is_ascii_hexdigit())
        && text
            .chars()
            .all(|character| character.is_ascii_hexdigit() || character == '-')
}

#[test]
fn matchmaking_and_rejoining_use_their_own_roblox_links() {
    assert_eq!(
        Destination::AnyServer { place_id: 1818 }
            .into_uri()
            .as_deref(),
        Some("roblox://experiences/start?placeId=1818")
    );
    assert_eq!(
        Destination::Server {
            place_id: 1818,
            job_id: "aa-bb".into(),
        }
        .into_uri()
        .as_deref(),
        Some("roblox://experiences/start?placeId=1818&gameInstanceId=aa-bb")
    );
}
