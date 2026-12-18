//! Sports from data, not from web pages.
//!
//! Fixtures and league tables live in pages built by scripts or behind bot
//! checks, so the web search found the right sites (LaLiga, Flashscore) and
//! read no score from them: 7 of 10 sports questions came back "could not
//! verify" on E2B (2026-10-04). Public sports data answers them in a second.
//!
//! Sources, tried in order so one being down never leaves the question empty:
//! ESPN's public JSON (football leagues, the Champions League, the NBA),
//! TheSportsDB (a second opinion for a team's next and last match), Jolpica
//! (Formula 1). What comes back is a few short facts, each with its date in the
//! person's own time, which the engine turns into the answer like any other
//! evidence. Newest wins: ESPN lists a season's games out of date order, and a
//! result from August must never pass for last night's.

use std::sync::{Mutex, OnceLock};
use time::{Date, Month, OffsetDateTime, PrimitiveDateTime, Time, UtcOffset};

/// What the person asked about.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ask {
    NextMatch,
    LastResult,
    Standings,
    F1LastRace,
    F1NextRace,
    /// "This weekend's results in Spain": every game a league finished lately.
    Roundup,
    /// "¿Cómo va el Barça?", "how is Liverpool doing": where a team stands in
    /// its league and how its last game went.
    TeamStatus,
    /// "What NBA games are there this weekend": a league's games coming up.
    /// Asked this, the app gave the NBA table three times (2026-10-13): there
    /// was no way to read a league's coming games, so the table stood in.
    Fixtures,
}

/// One fact for the engine, with where it came from.
#[derive(Clone, Debug)]
pub struct Fact {
    pub title: String,
    pub url: String,
    pub snippet: String,
}

/// The facts and the source that gave them, or None to fall back to the web.
pub struct Found {
    pub source: &'static str,
    pub facts: Vec<Fact>,
}

/// (ESPN sport, ESPN league, how people name the league).
const LEAGUES: &[(&str, &str, &str, &[&str])] = &[
    ("soccer", "esp.1", "La Liga", &["la liga", "laliga", "liga espanola", "primera division", "liga santander", "spain", "espana", "spanish"]),
    ("soccer", "eng.1", "Premier League", &["premier league", "premier", "liga inglesa", "england", "inglaterra", "english"]),
    ("soccer", "ita.1", "Serie A", &["serie a", "liga italiana", "calcio", "italy", "italia", "italian"]),
    ("soccer", "ger.1", "Bundesliga", &["bundesliga", "liga alemana", "germany", "alemania", "german"]),
    ("soccer", "fra.1", "Ligue 1", &["ligue 1", "liga francesa", "france", "francia", "french"]),
    ("soccer", "uefa.champions", "Champions League", &["champions league", "champions", "liga de campeones"]),
    ("basketball", "nba", "NBA", &["nba", "basketball"]),
    ("football", "nfl", "NFL", &["nfl", "american football", "futbol americano"]),
    ("baseball", "mlb", "MLB", &["mlb", "baseball", "beisbol"]),
];

/// Leagues whose teams' short names are everyday words ("Bills", "Giants",
/// "Cardinals"): a team there is found by its short name only when the
/// question names the league too, so "when are my next bills due" is not
/// about Buffalo.
const SHORT_NAMES_NEED_THE_LEAGUE: &[&str] = &["nfl", "mlb"];

/// Names people use that are not the official one, mapped to it.
const ALIASES: &[(&str, &str)] = &[
    ("barca", "Barcelona"),
    ("barsa", "Barcelona"),
    ("atleti", "Atlético Madrid"),
    ("atletico", "Atlético Madrid"),
    ("athletic de bilbao", "Athletic Club"),
    ("athletic bilbao", "Athletic Club"),
    ("el madrid", "Real Madrid"),
    // "Barça - Madrid": Madrid alone is Real Madrid; Atlético is always named.
    ("madrid", "Real Madrid"),
    ("betis", "Real Betis"),
    ("la real", "Real Sociedad"),
    ("man utd", "Manchester United"),
    ("man united", "Manchester United"),
    ("man city", "Manchester City"),
    ("spurs", "Tottenham Hotspur"),
    ("inter", "Internazionale"),
    ("juve", "Juventus"),
    ("psg", "Paris Saint-Germain"),
    ("bayern", "Bayern Munich"),
    ("dortmund", "Borussia Dortmund"),
];

/// Whether a word someone typed is the word looked for: the same, the same
/// with an "s" more or less ("nbas", "standing"), or, from six letters, one
/// slip of the keyboard away ("amdrid"). Exact words only made "com va el
/// amdrid en la liga" and "tell me nbas standing" miss the sports data and come
/// back "could not verify", while the same questions typed carefully were
/// answered (a friend's tests, 2026-10-09). Both words normalized.
pub fn same_word(typed: &str, wanted: &str) -> bool {
    if typed == wanted {
        return true;
    }
    let plural_of = |longer: &str, shorter: &str| shorter.len() >= 3 && longer.strip_suffix('s') == Some(shorter);
    if plural_of(typed, wanted) || plural_of(wanted, typed) {
        return true;
    }
    typed.chars().count() >= 6 && wanted.chars().count() >= 6 && one_slip_apart(typed, wanted)
}

/// One letter wrong, missing or extra, or two neighbours swapped.
fn one_slip_apart(a: &str, b: &str) -> bool {
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();
    let start = a.iter().zip(&b).take_while(|(x, y)| x == y).count();
    let (a, b) = (&a[start..], &b[start..]);
    match (a.len(), b.len()) {
        (0, 0) => true,
        (la, lb) if la == lb => a[1..] == b[1..] || (la >= 2 && a[0] == b[1] && a[1] == b[0] && a[2..] == b[2..]),
        (la, lb) if la == lb + 1 => a[1..] == *b,
        (la, lb) if la + 1 == lb => *a == b[1..],
        _ => false,
    }
}

/// Whether the words of `phrase` appear one after another among `words`,
/// each allowed a slip (`same_word`). Both normalized.
pub fn has_phrase(words: &[&str], phrase: &str) -> bool {
    let wanted: Vec<&str> = phrase.split_whitespace().collect();
    !wanted.is_empty()
        && words.len() >= wanted.len()
        && words
            .windows(wanted.len())
            .any(|window| window.iter().zip(&wanted).all(|(typed, wanted)| same_word(typed, wanted)))
}

pub fn ask_kind(query: &str) -> Option<Ask> {
    let q = crate::routing::normalize(query);
    // Doubled letters typed in a hurry ("como vaa el barca") read as single.
    let mut squeezed = String::with_capacity(q.len());
    for c in q.chars() {
        if squeezed.chars().last() != Some(c) || !c.is_alphabetic() {
            squeezed.push(c);
        }
    }
    let words: Vec<&str> = q.split_whitespace().collect();
    let squeezed_words: Vec<&str> = squeezed.split_whitespace().collect();
    let has = |phrases: &[&str]| phrases.iter().any(|p| has_phrase(&words, p) || has_phrase(&squeezed_words, p));
    // Said with "not" before it, a word asks for anything but that: "not the
    // standings, the games this weekend" got the table (2026-10-13).
    let has_unsaid = |phrases: &[&str]| phrases.iter().any(|p| has_phrase(&words, p) && !said_not(&words, p));
    // "Com va" is how Catalan asks it.
    let doing = has(&[" como va ", " como van ", " com va ", " com van ", " que tal va ", " que tal van ", " como le va ", " como les va "])
        || (has(&[" how is ", " how are ", " how s ", " hows "]) && has(&[" doing ", " going "]));
    let f1 = has(&[" f1 ", " formula 1 ", " formula one ", " gran premio ", " grand prix "]);
    let next = has(&[
        " next ", " proximo ", " proxima ", " cuando juega ", " when do ", " when does ", " when is ",
        " contra quien juega ", " who do ", " who does ", " upcoming ", " siguiente ",
    ]);
    let last = has(&[
        " last ", " ultimo ", " ultima ", " como quedo ", " como quedaron ", " how did ", " who won ",
        " quien gano ", " result ", " resultado ", " score ", " marcador ", " ayer ", " yesterday ",
        " last night ", " anoche ",
    ]);
    let roundup = has(&[" results ", " resultados ", " scores "])
        && has(&[" weekend ", " fin de semana ", " this week ", " esta semana ", " jornada ", " matchday "]);
    let table = has_unsaid(&[
        " top of ", " leading ", " leads ", " leader ", " standings ", " table ", " clasificacion ", " va primero ",
        " va lider ", " lider ", " who is first ", " quien va ", " primero en ",
    ]);
    let games = has(&[
        " games ", " game ", " matches ", " match ", " fixtures ", " schedule ", " partidos ", " partido ",
        " calendario ", " horario ", " who plays ", " quien juega ", " juegan ", " playing ", " play ",
    ]);
    let fixtures = games && coming_days(query).is_some();
    // F1 answers only what it was asked. "is there f1 this weekend? what time in spain" and "how many
    // points between 1st and 2nd" both got "Last Formula 1 race: Brazil, won by Norris" (fresh
    // round-10 set, m21, 21 Nov). The championship is for the web: this source has no standings.
    if f1 {
        let soon = has(&[
            " this weekend ", " weekend ", " este finde ", " este fin de semana ", " fin de semana ", " today ", " hoy ", " tomorrow ", " manana ",
            " what time ", " a que hora ", " a q hora ", " is there ", " hay ", " cuando es ", " when s ", " aquest cap de setmana ",
        ]);
        let championship = table || has(&[" championship ", " standings ", " points ", " puntos ", " punts ", " mundial ", " campeonato ", " constructors ", " constructores ", " leading ", " clasificacion "]);
        return if championship {
            None
        } else if next || soon {
            Some(Ask::F1NextRace)
        } else if last {
            Some(Ask::F1LastRace)
        } else {
            None
        };
    }
    if table {
        Some(Ask::Standings)
    } else if doing && !next && !last {
        Some(Ask::TeamStatus)
    } else if roundup {
        Some(Ask::Roundup)
    } else if fixtures && !last {
        Some(Ask::Fixtures)
    } else if next {
        Some(Ask::NextMatch)
    } else if last {
        Some(Ask::LastResult)
    } else {
        None
    }
}

/// Answer a sports question from data, or None for "not a sports question we
/// can do" — the web search then runs as before.
pub fn lookup(query: &str) -> Option<Found> {
    lookup_as(query, ask_kind(query)?)
}

/// The same, for a question already known to be about sports (the embedding
/// router said so): when none of the asking words is there ("liverpool
/// score"), the table of a league it names, else how the team it names is
/// doing.
///
/// With no asking word, the table or a team's state stands in only for a
/// question that is little more than the name ("la liga", "liverpool
/// score"): "who is top scorer in la liga this season" got the league table
/// (2026-10-14). Data that answers another question is not an answer; the
/// web is asked instead.
pub fn lookup_known_sports(query: &str) -> Option<Found> {
    let ask = match ask_kind(query) {
        Some(ask) => ask,
        None if coming_days(query).is_some() && league_named(query).is_some() => Ask::Fixtures,
        None => {
            let names: Vec<String> = match league_named(query) {
                Some((_, league, _)) => LEAGUES
                    .iter()
                    .filter(|(_, code, _, _)| *code == league)
                    .flat_map(|(_, _, name, aliases)| std::iter::once(name.to_string()).chain(aliases.iter().map(|a| a.to_string())))
                    .collect(),
                None => {
                    let team = team_in(query)?;
                    vec![team.name.clone(), team.short.clone()]
                }
            };
            if words_besides(query, &names) > 1 {
                return None;
            }
            if league_named(query).is_some() { Ask::Standings } else { Ask::TeamStatus }
        }
    };
    lookup_as(query, ask)
}

/// How many words of a question are not in any of `names` (and not "the",
/// "el", "la"): "la liga" 0, "premier league today" 1, "laliga top scorer" 2.
fn words_besides(query: &str, names: &[String]) -> usize {
    let name_words: Vec<String> = names.iter().flat_map(|n| crate::routing::normalize(n).split_whitespace().map(str::to_string).collect::<Vec<_>>()).collect();
    crate::routing::normalize(query)
        .split_whitespace()
        .filter(|w| !matches!(*w, "the" | "el" | "la" | "los" | "las" | "de" | "del" | "in" | "en"))
        .filter(|w| !name_words.iter().any(|n| same_word(w, n)))
        .count()
}

/// Whether "not" or "no" comes just before `phrase` (both normalized).
fn said_not(words: &[&str], phrase: &str) -> bool {
    let wanted: Vec<&str> = phrase.split_whitespace().collect();
    if wanted.is_empty() || words.len() < wanted.len() {
        return false;
    }
    (0..=words.len() - wanted.len()).any(|start| {
        words[start..start + wanted.len()].iter().zip(&wanted).all(|(typed, wanted)| same_word(typed, wanted))
            && words[start.saturating_sub(2)..start].iter().any(|w| matches!(*w, "not" | "no" | "nor" | "ni" | "dont"))
    })
}

/// The days a question asks about, in the person's own days: "tonight",
/// "tomorrow", "this weekend" (Friday to Sunday), "this week" or "coming up"
/// (seven days). None when it names no time to come.
pub fn coming_days(query: &str) -> Option<(Date, Date)> {
    coming_days_from(query, local(OffsetDateTime::now_utc()).date())
}

fn coming_days_from(query: &str, today: Date) -> Option<(Date, Date)> {
    let q = crate::routing::normalize(query);
    let words: Vec<&str> = q.split_whitespace().collect();
    let has = |phrases: &[&str]| phrases.iter().any(|p| has_phrase(&words, p));
    let day = |n: i64| today + time::Duration::days(n);
    let weekday = today.weekday().number_days_from_monday() as i64;
    if has(&["weekend", "fin de semana", "finde", "findesemana"]) {
        Some((day((4 - weekday).max(0)), day(6 - weekday)))
    } else if has(&["tomorrow", "manana"]) {
        Some((day(1), day(1)))
    } else if has(&["today", "tonight", "hoy", "esta noche"]) {
        Some((today, today))
    } else if has(&[
        "this week", "esta semana", "next week", "semana que viene", "proxima semana", "upcoming", "coming up",
    ]) {
        Some((today, day(6)))
    } else {
        None
    }
}

fn lookup_as(query: &str, ask: Ask) -> Option<Found> {
    match ask {
        Ask::F1LastRace | Ask::F1NextRace => f1(ask),
        Ask::Standings => {
            let (sport, league, name) = league_named(query).or_else(|| team_in(query).map(|t| (t.sport, t.league, t.league_name)))?;
            espn_standings(sport, league, name)
        }
        Ask::Fixtures => {
            let leagues = leagues_named(query);
            if leagues.is_empty() {
                // A team's games: its next one.
                let team = team_in(query)?;
                return espn_team_match(&team, Ask::NextMatch).or_else(|| sportsdb_team_match(&team, Ask::NextMatch));
            }
            let (from, to) = coming_days(query).unwrap_or_else(|| {
                let today = local(OffsetDateTime::now_utc()).date();
                (today, today + time::Duration::days(6))
            });
            let facts: Vec<Fact> =
                leagues.iter().filter_map(|(sport, league, name)| espn_fixtures(sport, league, name, from, to)).collect();
            (!facts.is_empty()).then_some(Found { source: "ESPN", facts })
        }
        Ask::Roundup => {
            let (sport, league, name) = league_named(query).or_else(|| team_in(query).map(|t| (t.sport, t.league, t.league_name)))?;
            espn_roundup(sport, league, name)
        }
        Ask::NextMatch | Ask::LastResult => {
            let team = team_in(query)?;
            // Two teams named: their game, or nothing (the web answers). "el último
            // Barça - Madrid" got Barcelona's last game, against Atlético (robot,
            // 2026-11-09).
            if let Some(other) = opponent_in(query, &team) {
                return espn_team_match_against(&team, &other, ask);
            }
            espn_team_match(&team, ask).or_else(|| sportsdb_team_match(&team, ask))
        }
        Ask::TeamStatus => {
            let team = team_in(query)?;
            let mut facts = Vec::new();
            if let Some(standing) = espn_team_standing(&team) {
                facts.extend(standing.facts);
            }
            if let Some(last) = espn_team_match(&team, Ask::LastResult).or_else(|| sportsdb_team_match(&team, Ask::LastResult)) {
                facts.extend(last.facts);
            }
            (!facts.is_empty()).then_some(Found { source: "ESPN", facts })
        }
    }
}

/// Where one team stands: "Barcelona is 1st in La Liga with 21 points (leader:
/// Barcelona, 21 points)." Its own row, wherever it is in the table.
fn espn_team_standing(team: &Team) -> Option<Found> {
    let url = format!("https://site.api.espn.com/apis/v2/sports/{}/{}/standings", team.sport, team.league);
    let data = get_json(&url)?;
    let line = team_standing_line(&data, team)?;
    Some(Found {
        source: "ESPN",
        facts: vec![Fact {
            title: format!("{} in the {} table", team.name, team.league_name),
            url: espn_page(team.sport, team.league, "standings"),
            snippet: format!("{line} ({})", local_day(OffsetDateTime::now_utc())),
        }],
    })
}

/// A group's rows in the league's own order. ESPN sends football by rank but
/// the NBA in no order: the Knicks, seeded 15th of 15, came first and were
/// called top of the East (2026-10-13). Rows say their place ("rank", or
/// "playoffSeed" where there is no rank); rows without one keep their turn.
fn entries_in_order(group: &serde_json::Value) -> Vec<serde_json::Value> {
    let mut entries = group["standings"]["entries"].as_array().cloned().unwrap_or_default();
    let place = place_of;
    entries.sort_by(|a, b| match (place(a), place(b)) {
        (Some(x), Some(y)) => x.total_cmp(&y),
        (Some(_), None) => std::cmp::Ordering::Less,
        (None, Some(_)) => std::cmp::Ordering::Greater,
        (None, None) => std::cmp::Ordering::Equal,
    });
    entries
}

/// The place a row says it holds: its rank, or its seed where there is none.
fn place_of(entry: &serde_json::Value) -> Option<f64> {
    entry["stats"].as_array().and_then(|stats| {
        ["rank", "playoffSeed"].iter().find_map(|name| {
            let stat = stats.iter().find(|s| s["name"] == *name)?;
            stat["value"].as_f64().or_else(|| stat["displayValue"].as_str()?.trim().parse().ok())
        })
    })
}

/// Whether the table is from games before the season: ESPN names the season
/// type it sends ("Preseason" for the NBA in October).
pub fn season_is_preseason(data: &serde_json::Value) -> bool {
    let sent = data["children"][0]["standings"]["seasonType"].as_i64();
    data["seasons"][0]["types"].as_array().into_iter().flatten().any(|kind| {
        kind["id"].as_str().and_then(|id| id.parse::<i64>().ok()) == sent
            && kind["name"].as_str().is_some_and(|name| name.to_lowercase().contains("preseason"))
    })
}

/// The team's own row in a standings reply. Pure, for tests.
pub fn team_standing_line(data: &serde_json::Value, team: &Team) -> Option<String> {
    for group in data["children"].as_array().into_iter().flatten() {
        let entries = entries_in_order(group);
        let stat = |entry: &serde_json::Value, name: &str| {
            entry["stats"]
                .as_array()
                .and_then(|stats| stats.iter().find(|s| s["name"] == name))
                .and_then(|s| s["displayValue"].as_str())
                .map(str::to_string)
        };
        let detail = |entry: &serde_json::Value| {
            if stat(entry, "ties").is_some() {
                stat(entry, "points").map(|p| format!("{p} points"))
            } else {
                stat(entry, "wins").zip(stat(entry, "losses")).map(|(w, l)| format!("{w} won, {l} lost"))
            }
            .unwrap_or_default()
        };
        let mine = entries.iter().position(|entry| {
            entry["team"]["id"].as_str() == Some(team.id.as_str())
                || entry["team"]["displayName"].as_str() == Some(team.name.as_str())
        });
        if let Some(rank) = mine {
            let leader = entries.first().map(|e| e["team"]["displayName"].as_str().unwrap_or("?").to_string()).unwrap_or_default();
            let place = place_of(&entries[rank]).map_or(rank + 1, |p| p as usize);
            let suffix = match (place % 10, place % 100) {
                (1, n) if n != 11 => "st",
                (2, n) if n != 12 => "nd",
                (3, n) if n != 13 => "rd",
                _ => "th",
            };
            let in_group = group["name"].as_str().filter(|_| data["children"].as_array().map_or(0, |c| c.len()) > 1);
            let league = in_group.map(str::to_string).unwrap_or_else(|| team.league_name.to_string());
            let league = if season_is_preseason(data) { format!("{league} (pre-season)") } else { league };
            let leader_note = if rank == 0 {
                String::new()
            } else {
                format!("; the leader, {leader}, has {}", detail(&entries[0]))
            };
            return Some(format!("{} is {place}{suffix} in {league} with {}{leader_note}", team.name, detail(&entries[rank])));
        }
    }
    None
}

fn league_named(query: &str) -> Option<(&'static str, &'static str, &'static str)> {
    leagues_named(query).into_iter().next()
}

/// Every league the question names, in the order of the list: "NBA and
/// American football games this weekend" asks for two.
fn leagues_named(query: &str) -> Vec<(&'static str, &'static str, &'static str)> {
    let q = crate::routing::normalize(query);
    let words: Vec<&str> = q.split_whitespace().collect();
    LEAGUES
        .iter()
        .filter(|(_, _, _, names)| names.iter().any(|n| has_phrase(&words, n)))
        .map(|(sport, league, name, _)| (*sport, *league, *name))
        .collect()
}

#[derive(Clone, Debug)]
pub struct Team {
    pub name: String,
    pub short: String,
    pub id: String,
    pub sport: &'static str,
    pub league: &'static str,
    pub league_name: &'static str,
}

fn teams() -> Vec<Team> {
    static TEAMS: OnceLock<Mutex<Vec<Team>>> = OnceLock::new();
    let cache = TEAMS.get_or_init(|| Mutex::new(Vec::new()));
    if let Ok(cached) = cache.lock() {
        if !cached.is_empty() {
            return cached.clone();
        }
    }
    let mut all = Vec::new();
    for (sport, league, league_name, _) in LEAGUES {
        let url = format!("https://site.api.espn.com/apis/site/v2/sports/{sport}/{league}/teams");
        if let Some(data) = get_json(&url) {
            all.extend(parse_espn_teams(&data, sport, league, league_name));
        }
    }
    if let Ok(mut cached) = cache.lock() {
        if !all.is_empty() {
            *cached = all.clone();
        }
    }
    all
}

pub fn parse_espn_teams(data: &serde_json::Value, sport: &'static str, league: &'static str, league_name: &'static str) -> Vec<Team> {
    data["sports"][0]["leagues"][0]["teams"]
        .as_array()
        .map(|teams| {
            teams
                .iter()
                .filter_map(|t| {
                    let t = &t["team"];
                    Some(Team {
                        name: t["displayName"].as_str()?.to_string(),
                        short: t["shortDisplayName"].as_str().unwrap_or("").to_string(),
                        id: t["id"].as_str()?.to_string(),
                        sport,
                        league,
                        league_name,
                    })
                })
                .collect()
        })
        .unwrap_or_default()
}

fn team_in(query: &str) -> Option<Team> {
    pick_team(query, &teams())
}

/// "y el madrid?" after "como quedo el barça en su ultimo partido": the same question about the
/// team the follow-up names. The search was written for Barcelona again and gave nothing (Breaker
/// R8-14, 20 Nov). Only for a sports question and a follow-up of a few words.
pub fn swap_team(anchor: &str, follow_up: &str) -> Option<String> {
    if ask_kind(anchor).is_none() || follow_up.split_whitespace().count() > 5 {
        return None;
    }
    swap_team_with(anchor, follow_up, &teams())
}

/// The same, pure, for tests.
pub fn swap_team_with(anchor: &str, follow_up: &str, teams: &[Team]) -> Option<String> {
    let new = pick_team(follow_up, teams)?;
    let old = pick_team(anchor, teams)?;
    if new.name == old.name {
        return None;
    }
    let old_full = crate::routing::normalize(&old.name);
    let mut names: Vec<String> = vec![old_full.clone(), crate::routing::normalize(&old.short)];
    names.extend(ALIASES.iter().filter(|(_, official)| crate::routing::normalize(official) == old_full).map(|(alias, _)| alias.to_string()));
    names.retain(|n| n.len() >= 3);
    names.sort_by_key(|n| std::cmp::Reverse(n.len()));
    let plain = format!(" {} ", crate::routing::normalize(anchor));
    let said = names.iter().find(|n| plain.contains(&format!(" {n} ")))?;
    Some(plain.replacen(&format!(" {said} "), &format!(" {} ", new.name), 1).trim().to_string())
}

/// A second team in the question, once the first one's words are taken out.
fn opponent_in(query: &str, first: &Team) -> Option<Team> {
    pick_opponent(query, first, &teams())
}

/// The same, pure, for tests.
pub fn pick_opponent(query: &str, first: &Team, teams: &[Team]) -> Option<Team> {
    let first_full = crate::routing::normalize(&first.name);
    let mut gone: Vec<String> = vec![first_full.clone(), crate::routing::normalize(&first.short)];
    gone.extend(ALIASES.iter().filter(|(_, official)| crate::routing::normalize(official) == first_full).map(|(alias, _)| alias.to_string()));
    let mut rest = format!(" {} ", crate::routing::normalize(query));
    for name in gone.iter().filter(|n| n.len() >= 3) {
        rest = rest.replace(&format!(" {name} "), " ");
    }
    pick_team(&rest, teams).filter(|other| other.name != first.name)
}

/// The last (or next) game between two teams, from the first one's schedule.
fn espn_team_match_against(team: &Team, other: &Team, ask: Ask) -> Option<Found> {
    let url = format!(
        "https://site.api.espn.com/apis/site/v2/sports/{}/{}/teams/{}/schedule{}",
        team.sport,
        team.league,
        team.id,
        if matches!(ask, Ask::NextMatch) && team.sport == "soccer" { "?fixture=true" } else { "" }
    );
    let games = parse_espn_schedule(&get_json(&url)?);
    let theirs: Vec<&Game> = games.iter().filter(|g| game_involves(&g.name, other)).collect();
    let now = OffsetDateTime::now_utc();
    let fact = match ask {
        Ask::NextMatch => theirs
            .iter()
            .filter(|g| !g.completed && g.when >= now - time::Duration::hours(3))
            .min_by_key(|g| g.when)
            .map(|g| (format!("{} v {}: next game", team.name, other.name), format!("Next: {} ({}), {}.", g.name, team.league_name, local_when(g.when)))),
        _ => theirs
            .iter()
            .filter(|g| g.completed)
            .max_by_key(|g| g.when)
            .map(|g| (format!("{} v {}: last result", team.name, other.name), format!("Last played: {}, {} ({}, {}).", g.name, g.score, team.league_name, local_day(g.when)))),
    }?;
    Some(Found {
        source: "ESPN",
        facts: vec![Fact { title: fact.0, url: espn_page(team.sport, team.league, &format!("team/_/id/{}", team.id)), snippet: fact.1 }],
    })
}

/// Whether a game's name ("Real Madrid at Barcelona") has this team in it.
pub fn game_involves(game_name: &str, team: &Team) -> bool {
    let game = format!(" {} ", crate::routing::normalize(game_name));
    [&team.name, &team.short]
        .iter()
        .map(|n| crate::routing::normalize(n))
        .any(|n| n.len() >= 3 && game.contains(&format!(" {n} ")))
}

/// The team the question names: an alias, the full name or the short name,
/// the longest match winning ("Real Madrid" over "Madrid"). Pure, for tests.
pub fn pick_team(query: &str, teams: &[Team]) -> Option<Team> {
    let q = crate::routing::normalize(query);
    let words: Vec<&str> = q.split_whitespace().collect();
    let contains = |name: &str| {
        let n = crate::routing::normalize(name);
        n.len() >= 3 && has_phrase(&words, &n)
    };
    let alias_target = ALIASES
        .iter()
        .filter(|(alias, _)| has_phrase(&words, alias))
        .max_by_key(|(alias, _)| alias.len())
        .map(|(_, official)| crate::routing::normalize(official));
    let named: Vec<&str> = leagues_named(query).into_iter().map(|(_, league, _)| league).collect();
    let mut best: Option<(usize, &Team)> = None;
    for team in teams {
        let short_ok = !SHORT_NAMES_NEED_THE_LEAGUE.contains(&team.league) || named.contains(&team.league);
        let full = crate::routing::normalize(&team.name);
        let score = if alias_target.as_deref() == Some(full.as_str()) {
            100 + full.len()
        } else if contains(&team.name) {
            50 + full.len()
        } else if short_ok && contains(&team.short) {
            team.short.len()
        } else {
            0
        };
        if score > 0 && best.map_or(true, |(s, _)| score > s) {
            best = Some((score, team));
        }
    }
    best.map(|(_, t)| t.clone())
}

fn espn_team_match(team: &Team, ask: Ask) -> Option<Found> {
    let fixtures = matches!(ask, Ask::NextMatch) && team.sport == "soccer";
    let url = format!(
        "https://site.api.espn.com/apis/site/v2/sports/{}/{}/teams/{}/schedule{}",
        team.sport,
        team.league,
        team.id,
        if fixtures { "?fixture=true" } else { "" }
    );
    let data = get_json(&url)?;
    let games = parse_espn_schedule(&data);
    let now = OffsetDateTime::now_utc();
    let fact = match ask {
        Ask::NextMatch => games
            .iter()
            .filter(|g| !g.completed && g.when >= now - time::Duration::hours(3))
            .min_by_key(|g| g.when)
            .map(|g| (format!("{}'s next game", team.name), format!("Next: {} ({}), {}.", g.name, team.league_name, local_when(g.when)))),
        _ => games
            .iter()
            .filter(|g| g.completed)
            .max_by_key(|g| g.when)
            .map(|g| (format!("{}'s last result", team.name), format!("Last played: {}, {} ({}, {}).", g.name, g.score, team.league_name, local_day(g.when)))),
    }?;
    Some(Found {
        source: "ESPN",
        facts: vec![Fact { title: fact.0, url: espn_page(team.sport, team.league, &format!("team/_/id/{}", team.id)), snippet: fact.1 }],
    })
}

/// One game from a schedule.
#[derive(Clone, Debug)]
pub struct Game {
    pub when: OffsetDateTime,
    pub name: String,
    pub score: String,
    pub completed: bool,
}

/// ESPN's schedule events, in whatever order ESPN sends them. Pure, for tests.
pub fn parse_espn_schedule(data: &serde_json::Value) -> Vec<Game> {
    data["events"]
        .as_array()
        .map(|events| {
            events
                .iter()
                .filter_map(|e| {
                    let when = parse_espn_time(e["date"].as_str()?)?;
                    let competition = &e["competitions"][0];
                    let completed = competition["status"]["type"]["completed"].as_bool().unwrap_or(false);
                    let score = competition["competitors"]
                        .as_array()
                        .map(|sides| {
                            sides
                                .iter()
                                .map(|side| {
                                    let name = side["team"]["displayName"].as_str().unwrap_or("?");
                                    let points = side["score"]["displayValue"]
                                        .as_str()
                                        .or_else(|| side["score"].as_str())
                                        .unwrap_or("?");
                                    format!("{name} {points}")
                                })
                                .collect::<Vec<_>>()
                                .join(" – ")
                        })
                        .unwrap_or_default();
                    Some(Game { when, name: e["name"].as_str().unwrap_or("").to_string(), score, completed })
                })
                .collect()
        })
        .unwrap_or_default()
}

fn espn_standings(sport: &str, league: &str, league_name: &str) -> Option<Found> {
    let url = format!("https://site.api.espn.com/apis/v2/sports/{sport}/{league}/standings");
    let data = get_json(&url)?;
    let lines = parse_espn_standings(&data);
    if lines.is_empty() {
        return None;
    }
    Some(Found {
        source: "ESPN",
        facts: vec![Fact {
            title: format!("{league_name} table"),
            url: espn_page(sport, league, "standings"),
            snippet: format!(
                "{league_name}{} table as of {}: {}.",
                if season_is_preseason(&data) { " pre-season" } else { "" },
                local_day(OffsetDateTime::now_utc()),
                lines.join("; ")
            ),
        }],
    })
}

/// "1. Barcelona, 21 points" for the top five of each group. Pure, for tests.
pub fn parse_espn_standings(data: &serde_json::Value) -> Vec<String> {
    let mut lines = Vec::new();
    for group in data["children"].as_array().into_iter().flatten() {
        let label = group["name"].as_str().unwrap_or("");
        let entries = entries_in_order(group);
        for (rank, entry) in entries.iter().take(5).enumerate() {
            let team = entry["team"]["displayName"].as_str().unwrap_or("?");
            let stat = |name: &str| {
                entry["stats"]
                    .as_array()
                    .and_then(|stats| stats.iter().find(|s| s["name"] == name))
                    .and_then(|s| s["displayValue"].as_str())
                    .map(str::to_string)
            };
            // Points where games can be drawn (football); wins and losses where
            // they cannot (the NBA, whose "points" is a scoring margin and read
            // "-0.5 points", 2026-10-05).
            let won_lost = stat("wins").zip(stat("losses")).map(|(w, l)| format!("{w} won, {l} lost"));
            let detail = if stat("ties").is_some() {
                stat("points").map(|p| format!("{p} points")).or(won_lost)
            } else {
                won_lost.or_else(|| stat("points").map(|p| format!("{p} points")))
            }
            .unwrap_or_default();
            let prefix = if label.is_empty() || data["children"].as_array().map_or(0, |c| c.len()) < 2 {
                String::new()
            } else {
                format!("{label} ")
            };
            lines.push(format!("{prefix}{}. {team}, {detail}", place_of(entry).map_or(rank + 1, |p| p as usize)));
        }
    }
    lines
}

/// The league's most recent matchday: today and back, one request a day (ESPN
/// refuses a date range here), until a day with finished games is found, then
/// the three days before it too. "No games this weekend" is true and useless
/// when the last round was two weeks ago, so the last round is what comes back.
fn espn_roundup(sport: &str, league: &str, league_name: &str) -> Option<Found> {
    let today = local(OffsetDateTime::now_utc()).date();
    let mut games = Vec::new();
    let mut first_url = String::new();
    let mut found_on: Option<i64> = None;
    for back in 0..16i64 {
        if found_on.is_some_and(|first| back > first + 3) {
            break;
        }
        let day = today - time::Duration::days(back);
        let url = format!(
            "https://site.api.espn.com/apis/site/v2/sports/{sport}/{league}/scoreboard?dates={:04}{:02}{:02}",
            day.year(),
            day.month() as u8,
            day.day()
        );
        if first_url.is_empty() {
            first_url = url.clone();
        }
        let finished: Vec<Game> = get_json(&url)
            .map(|data| parse_espn_schedule(&data).into_iter().filter(|g| g.completed).collect())
            .unwrap_or_default();
        if !finished.is_empty() && found_on.is_none() {
            found_on = Some(back);
        }
        games.extend(finished);
    }
    if games.is_empty() {
        return None;
    }
    games.sort_by_key(|g| g.when);
    let first = games.first().map(|g| local_day(g.when)).unwrap_or_default();
    let last = games.last().map(|g| local_day(g.when)).unwrap_or_default();
    let snippet = format!(
        "Latest {league_name} results (played {first} to {last}; today is {}): {}.",
        local_day(OffsetDateTime::now_utc()),
        games.iter().rev().take(12).map(|g| g.score.clone()).collect::<Vec<_>>().join("; ")
    );
    let _ = first_url;
    Some(Found { source: "ESPN", facts: vec![Fact { title: format!("{league_name} results"), url: espn_page(sport, league, "scoreboard"), snippet }] })
}

/// A league's games on the days asked, from ESPN's day-by-day scoreboard (one
/// request a day, side by side). A game belongs to the evening it is played
/// in America: one at 02:00 here on Saturday is Friday night's. With none on
/// those days, the next days with games, up to two weeks on, so "no games
/// this weekend" comes with when the next ones are.
fn espn_fixtures(sport: &str, league: &str, league_name: &str, from: Date, to: Date) -> Option<Fact> {
    let fetch = |first: Date, last: Date| -> Vec<Game> {
        let days: Vec<Date> = std::iter::successors(Some(first), |d| d.next_day())
            .take_while(|d| *d <= last.next_day().unwrap_or(last))
            .collect();
        let fetched: Vec<Game> = std::thread::scope(|scope| {
            let handles: Vec<_> = days
                .iter()
                .map(|day| {
                    let url = format!(
                        "https://site.api.espn.com/apis/site/v2/sports/{sport}/{league}/scoreboard?dates={:04}{:02}{:02}",
                        day.year(),
                        day.month() as u8,
                        day.day()
                    );
                    scope.spawn(move || get_json(&url).map(|data| parse_espn_schedule(&data)).unwrap_or_default())
                })
                .collect();
            handles.into_iter().flat_map(|h| h.join().unwrap_or_default()).collect()
        });
        games_on_evenings(fetched, first, last)
    };
    let games = fetch(from, to);
    let snippet = if !games.is_empty() {
        format!("{league_name} games from {}: {}.", days_span(from, to), games_list(&games))
    } else {
        let start = to.next_day()?;
        let later = fetch(start, start + time::Duration::days(13));
        let first = later.first().map(|g| evening_of(g.when))?;
        let same_days: Vec<Game> = later.into_iter().filter(|g| evening_of(g.when) <= first + time::Duration::days(1)).collect();
        let last = same_days.last().map(|g| evening_of(g.when)).unwrap_or(first);
        format!(
            "{league_name} has no games from {}; its next games, {}: {}.",
            days_span(from, to),
            days_span(first, last),
            games_list(&same_days)
        )
    };
    Some(Fact { title: format!("{league_name} games"), url: espn_page(sport, league, "schedule"), snippet })
}

/// The evening a game belongs to, in the person's own days.
fn evening_of(when: OffsetDateTime) -> Date {
    local(when - time::Duration::hours(8)).date()
}

/// The games played on the evenings from `first` to `last`, in time order,
/// each once. Pure, for tests.
fn games_on_evenings(mut games: Vec<Game>, first: Date, last: Date) -> Vec<Game> {
    games.retain(|g| (first..=last).contains(&evening_of(g.when)));
    games.sort_by_key(|g| g.when);
    games.dedup_by(|a, b| a.name == b.name && a.when == b.when);
    games
}

fn games_list(games: &[Game]) -> String {
    games
        .iter()
        .take(12)
        .map(|g| if g.completed { format!("{}, final", g.score) } else { format!("{}, {}", g.name, local_when(g.when)) })
        .collect::<Vec<_>>()
        .join("; ")
}

fn days_span(first: Date, last: Date) -> String {
    let day = |d: Date| {
        let t = d.with_time(Time::MIDNIGHT);
        format!("{} {} {} {}", t.weekday(), t.day(), t.month(), t.year())
    };
    if first == last {
        day(first)
    } else {
        format!("{} to {}", day(first), day(last))
    }
}

fn sportsdb_team_match(team: &Team, ask: Ask) -> Option<Found> {
    let search = format!(
        "https://www.thesportsdb.com/api/v1/json/123/searchteams.php?t={}",
        team.name.replace(' ', "_")
    );
    let id = get_json(&search)?["teams"][0]["idTeam"].as_str()?.to_string();
    let (url, key) = match ask {
        Ask::NextMatch => (format!("https://www.thesportsdb.com/api/v1/json/123/eventsnext.php?id={id}"), "events"),
        _ => (format!("https://www.thesportsdb.com/api/v1/json/123/eventslast.php?id={id}"), "results"),
    };
    let data = get_json(&url)?;
    let event = data[key].as_array()?.first()?;
    let name = event["strEvent"].as_str()?;
    let day = event["dateEvent"].as_str().unwrap_or("");
    let snippet = match ask {
        Ask::NextMatch => format!("Next: {name}, {day} {}.", event["strTime"].as_str().unwrap_or("").trim()),
        _ => format!(
            "Last played: {name}, {}–{} ({day}).",
            event["intHomeScore"].as_str().unwrap_or("?"),
            event["intAwayScore"].as_str().unwrap_or("?")
        ),
    };
    Some(Found {
        source: "TheSportsDB",
        facts: vec![Fact {
            title: format!("{} ({})", team.name, if matches!(ask, Ask::NextMatch) { "next" } else { "last" }),
            url: format!("https://www.thesportsdb.com/team/{id}"),
            snippet,
        }],
    })
}

fn f1(ask: Ask) -> Option<Found> {
    // The next race from the season's calendar: the source's own "next" still
    // pointed at a race that had started that morning.
    let url = match ask {
        Ask::F1NextRace => "https://api.jolpi.ca/ergast/f1/current.json",
        _ => "https://api.jolpi.ca/ergast/f1/current/last/results.json",
    };
    let data = get_json(url)?;
    let races = data["MRData"]["RaceTable"]["Races"].as_array()?;
    let now = OffsetDateTime::now_utc();
    let starts = |race: &serde_json::Value| {
        let date = race["date"].as_str().unwrap_or("");
        let clock = race["time"].as_str().unwrap_or("12:00:00Z");
        parse_espn_time(&format!("{date}T{}", clock.get(..5).unwrap_or("12:00")))
    };
    let race = match ask {
        Ask::F1NextRace => races.iter().find(|r| starts(r).is_some_and(|t| t > now))?,
        _ => races.first()?,
    };
    let name = race["raceName"].as_str()?;
    let date = race["date"].as_str().unwrap_or("");
    let snippet = match ask {
        Ask::F1NextRace => {
            let when = race["time"]
                .as_str()
                .and_then(|t| parse_espn_time(&format!("{date}T{}", t.trim_end_matches('Z').get(..5).unwrap_or("00:00"))))
                .map(local_when)
                .unwrap_or_else(|| date.to_string());
            format!("Next Formula 1 race: {name}, {when}.")
        }
        _ => {
            let winner = &race["Results"][0]["Driver"];
            format!(
                "Last Formula 1 race: {name} on {date}, won by {} {}.",
                winner["givenName"].as_str().unwrap_or(""),
                winner["familyName"].as_str().unwrap_or("?")
            )
        }
    };
    Some(Found {
        source: "Jolpica F1",
        facts: vec![Fact {
            title: format!("Formula 1: {name}"),
            url: match ask {
                Ask::F1NextRace => "https://www.formula1.com/en/racing".to_string(),
                _ => "https://www.formula1.com/en/results".to_string(),
            },
            snippet,
        }],
    })
}

/// A fact as the person reads it: in Spanish when they asked in Spanish, and a
/// table or a list of results as a list rather than one long line. The facts
/// are handed over as they are, like a price or the weather: rewritten by the
/// engine, the answer was lost (a table came back as "I have no access to live
/// data", 2026-10-05).
pub fn as_answer(snippet: &str, spanish: bool) -> String {
    let text = if spanish { in_spanish(snippet) } else { snippet.to_string() };
    let Some((head, rest)) = text.split_once(": ") else {
        return text;
    };
    let items: Vec<&str> = rest.trim_end_matches('.').split("; ").collect();
    if items.len() < 3 {
        return text;
    }
    let numbered = items.iter().all(|item| item.split_once(". ").is_some_and(|(n, _)| n.chars().all(|c| c.is_ascii_digit())));
    let lines: Vec<String> = items
        .iter()
        .map(|item| if numbered { item.to_string() } else { format!("- {item}") })
        .collect();
    format!("{head}:\n\n{}", lines.join("\n"))
}

fn in_spanish(snippet: &str) -> String {
    let mut out = format!(" {snippet}");
    for (english, spanish) in [
        (" Next Formula 1 race: ", " Próxima carrera de Fórmula 1: "),
        (" Last Formula 1 race: ", " Última carrera de Fórmula 1: "),
        (" Next: ", " Próximo partido: "),
        (" Last played: ", " Último partido: "),
        (" pre-season table as of ", " de pretemporada, clasificación a "),
        (" table as of ", ", clasificación a "),
        (" (pre-season)", " (pretemporada)"),
        (" Latest ", " Últimos resultados de "),
        (" has no games from ", " no tiene partidos del "),
        ("; its next games, ", "; sus próximos partidos, del "),
        (" games from ", ", partidos del "),
        (" results (played ", " (jugados del "),
        ("; today is ", "; hoy es "),
        (" points", " puntos"),
        (" won, ", " ganados, "),
        (" is 1st in ", " va 1º en "), (" is 2nd in ", " va 2º en "), (" is 3rd in ", " va 3º en "),
        ("th in ", "º en "), (" with ", " con "), ("; the leader, ", "; el líder, "), (", has ", ", tiene "),
        (" lost", " perdidos"),
        (" (local time)", " (hora local)"),
        (", won by ", ", ganada por "),
        (" on ", " el "),
        (" to ", " al "),
        ("Monday", "lunes"), ("Tuesday", "martes"), ("Wednesday", "miércoles"), ("Thursday", "jueves"),
        ("Friday", "viernes"), ("Saturday", "sábado"), ("Sunday", "domingo"),
        (" January ", " de enero de "), (" February ", " de febrero de "), (" March ", " de marzo de "),
        (" April ", " de abril de "), (" May ", " de mayo de "), (" June ", " de junio de "),
        (" July ", " de julio de "), (" August ", " de agosto de "), (" September ", " de septiembre de "),
        (" October ", " de octubre de "), (" November ", " de noviembre de "), (" December ", " de diciembre de "),
    ] {
        out = out.replace(english, spanish);
    }
    // "Real Madrid is 4th": the place in the table, in any position.
    for digit in '0'..='9' {
        out = out.replace(&format!(" is {digit}"), &format!(" va {digit}"));
    }
    // "City at Liverpool" is a visit; "at 17:30" is a time.
    let mut spoken = String::new();
    let mut rest = out.as_str();
    while let Some(at) = rest.find(" at ") {
        spoken.push_str(&rest[..at]);
        let after = &rest[at + 4..];
        spoken.push_str(if after.starts_with(|c: char| c.is_ascii_digit()) { " a las " } else { " visita a " });
        rest = after;
    }
    spoken.push_str(rest);
    spoken.trim_start().to_string()
}

/// The page a person can open for what was read from ESPN's data: the data
/// addresses show raw JSON, which is no use as a source link.
fn espn_page(sport: &str, league: &str, what: &str) -> String {
    if sport == "soccer" {
        match what {
            "standings" | "scoreboard" => format!("https://www.espn.com/soccer/{what}/_/league/{league}"),
            _ => format!("https://www.espn.com/soccer/{what}"),
        }
    } else {
        format!("https://www.espn.com/{league}/{what}")
    }
}

fn get_json(url: &str) -> Option<serde_json::Value> {
    let client = crate::browser::make_http_client(8).ok()?;
    let response = client
        .get(url)
        .header(reqwest::header::USER_AGENT, crate::browser::USER_AGENT_BROWSER)
        .header(reqwest::header::ACCEPT, "application/json")
        .send()
        .ok()?;
    if !response.status().is_success() {
        log::info!("[sports] {url} -> {}", response.status());
        return None;
    }
    serde_json::from_str(&response.text().ok()?).ok()
}

/// ESPN writes "2026-10-11T19:00Z" (no seconds), which strict RFC 3339 refuses.
pub fn parse_espn_time(text: &str) -> Option<OffsetDateTime> {
    let text = text.trim().trim_end_matches('Z');
    let (day, clock) = text.split_once('T')?;
    let mut d = day.split('-').map(|p| p.parse::<i32>().ok());
    let (y, m, dd) = (d.next()??, d.next()??, d.next()??);
    let mut c = clock.split(':').map(|p| p.get(..2).unwrap_or(p).parse::<u8>().ok());
    let (h, mi) = (c.next()??, c.next().flatten().unwrap_or(0));
    let date = Date::from_calendar_date(y, Month::try_from(m as u8).ok()?, dd as u8).ok()?;
    Some(PrimitiveDateTime::new(date, Time::from_hms(h, mi, 0).ok()?).assume_utc())
}

fn local(when: OffsetDateTime) -> OffsetDateTime {
    when.to_offset(UtcOffset::current_local_offset().unwrap_or(UtcOffset::UTC))
}

fn local_day(when: OffsetDateTime) -> String {
    let t = local(when);
    format!("{} {} {} {}", t.weekday(), t.day(), t.month(), t.year())
}

fn local_when(when: OffsetDateTime) -> String {
    let t = local(when);
    format!("{} at {:02}:{:02} (local time)", local_day(when), t.hour(), t.minute())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// ESPN's NBA standings as they came on 2026-10-13: in no order (the
    /// Knicks, seeded 15th, first), and pre-season.
    fn unsorted_preseason_nba() -> serde_json::Value {
        let entry = |name: &str, id: &str, wins: &str, losses: &str, seed: &str| {
            serde_json::json!({
                "team": {"displayName": name, "id": id},
                "stats": [
                    {"name": "wins", "displayValue": wins},
                    {"name": "losses", "displayValue": losses},
                    {"name": "playoffSeed", "displayValue": seed, "value": seed.parse::<f64>().unwrap()},
                ]
            })
        };
        serde_json::json!({
            "seasons": [{"types": [{"id": "1", "name": "Preseason"}, {"id": "2", "name": "Regular Season"}]}],
            "children": [
                {"name": "Eastern Conference", "standings": {"seasonType": 1, "entries": [
                    entry("New York Knicks", "18", "0", "3", "15"),
                    entry("Cleveland Cavaliers", "5", "1", "1", "1"),
                    entry("Chicago Bulls", "4", "1", "2", "12"),
                ]}},
                {"name": "Western Conference", "standings": {"seasonType": 1, "entries": [
                    entry("Golden State Warriors", "9", "2", "2", "1"),
                ]}},
            ]
        })
    }

    #[test]
    fn standings_are_read_in_their_own_order_and_preseason_is_said() {
        let data = unsorted_preseason_nba();
        let lines = parse_espn_standings(&data);
        assert_eq!(lines[0], "Eastern Conference 1. Cleveland Cavaliers, 1 won, 1 lost", "{lines:?}");
        assert!(lines[2].contains("15. New York Knicks"), "{lines:?}");
        assert!(season_is_preseason(&data));
        let knicks = Team { id: "18".into(), name: "New York Knicks".into(), short: "Knicks".into(), sport: "basketball", league: "nba", league_name: "NBA" };
        assert!(team_standing_line(&data, &knicks).is_some_and(|line| line.contains("15")), "{:?}", team_standing_line(&data, &knicks));
    }

    #[test]
    fn how_is_a_team_doing_is_a_sports_question() {
        for asked in ["como vaa el barca en la liga", "¿Cómo va el Barça en la liga?", "que tal va el madrid", "how is Liverpool doing?"] {
            assert_eq!(ask_kind(asked), Some(Ask::TeamStatus), "{asked}");
        }
        assert_eq!(ask_kind("¿cómo va la clasificación de la liga?"), Some(Ask::Standings));
        assert_eq!(ask_kind("¿cuándo juega el Barça?"), Some(Ask::NextMatch));
        assert_eq!(
            as_answer("Real Madrid is 4th in La Liga with 15 points; the leader, Barcelona, has 21 points", true),
            "Real Madrid va 4º en La Liga con 15 puntos; el líder, Barcelona, tiene 21 puntos"
        );
    }

    #[test]
    fn facts_read_as_answers() {
        let table = "La Liga table as of Monday 5 October 2026: 1. Barcelona, 21 points; 2. Atlético Madrid, 16 points; 3. Real Betis, 16 points.";
        assert_eq!(
            as_answer(table, true),
            "La Liga, clasificación a lunes 5 de octubre de 2026:\n\n1. Barcelona, 21 puntos\n2. Atlético Madrid, 16 puntos\n3. Real Betis, 16 puntos"
        );
        let next = "Next: Manchester City at Liverpool (Premier League), Sunday 11 October 2026 at 17:30 (local time).";
        assert_eq!(
            as_answer(next, true),
            "Próximo partido: Manchester City visita a Liverpool (Premier League), domingo 11 de octubre de 2026 a las 17:30 (hora local)."
        );
        assert_eq!(as_answer(next, false), next);
    }

    fn team(name: &str, short: &str) -> Team {
        Team { name: name.into(), short: short.into(), id: "1".into(), sport: "soccer", league: "esp.1", league_name: "La Liga" }
    }

    #[test]
    fn the_question_kind_is_read_in_both_languages() {
        assert_eq!(ask_kind("When do Real Madrid play next?"), Some(Ask::NextMatch));
        assert_eq!(ask_kind("¿Contra quién juega el Barça la próxima jornada?"), Some(Ask::NextMatch));
        assert_eq!(ask_kind("¿Cómo quedó el Athletic de Bilbao en su último partido?"), Some(Ask::LastResult));
        assert_eq!(ask_kind("Who is top of La Liga right now?"), Some(Ask::Standings));
        assert_eq!(ask_kind("¿Quién va primero en la Premier League?"), Some(Ask::Standings));
        assert_eq!(ask_kind("Who won the last Formula 1 race?"), Some(Ask::F1LastRace));
        assert_eq!(ask_kind("is there f1 this weekend? what time in spain"), Some(Ask::F1NextRace));
        assert_eq!(ask_kind("how many points between 1st and 2nd in f1"), None, "the championship is for the web");
        assert_eq!(ask_kind("who's leading the f1 championship rn"), None);
        assert_eq!(ask_kind("tell me about f1 cars"), None, "no race asked");
        assert_eq!(ask_kind("Explain the offside rule"), None);
        assert_eq!(ask_kind("Who leads Serie A?"), Some(Ask::Standings));
        assert_eq!(ask_kind("What were the main football results this weekend in Spain?"), Some(Ask::Roundup));
        assert_eq!(ask_kind("resultados de la jornada en Italia"), Some(Ask::Roundup));
        assert_eq!(league_named("results this weekend in Spain").map(|l| l.1), Some("esp.1"));
    }

    #[test]
    fn a_follow_up_swaps_the_team() {
        let teams = vec![team("Real Madrid", "Real Madrid"), team("Barcelona", "Barcelona"), team("Atlético Madrid", "Atlético")];
        assert_eq!(swap_team_with("como quedo el barça en su ultimo partido", "y el madrid?", &teams).as_deref(), Some("como quedo el Real Madrid en su ultimo partido"));
        assert_eq!(swap_team_with("como quedo el barça en su ultimo partido", "y el barça?", &teams), None);
        assert_eq!(swap_team_with("como quedo el barça en su ultimo partido", "y cuando juega?", &teams), None);
    }

    #[test]
    fn the_team_is_found_by_name_alias_or_short_name() {
        let teams = vec![
            team("Real Madrid", "Real Madrid"),
            team("Atlético Madrid", "Atlético"),
            team("Barcelona", "Barcelona"),
            team("Athletic Club", "Athletic"),
            team("Los Angeles Lakers", "Lakers"),
        ];
        assert_eq!(pick_team("When do Real Madrid play next?", &teams).unwrap().name, "Real Madrid");
        assert_eq!(pick_team("¿Contra quién juega el Barça?", &teams).unwrap().name, "Barcelona");
        assert_eq!(pick_team("como quedo el athletic de bilbao", &teams).unwrap().name, "Athletic Club");
        assert_eq!(pick_team("when is the next lakers game", &teams).unwrap().name, "Los Angeles Lakers");
        assert!(pick_team("how do magnets work", &teams).is_none());
    }

    #[test]
    fn two_teams_named_ask_for_their_game() {
        let teams = vec![team("Real Madrid", "Real Madrid"), team("Atlético Madrid", "Atlético"), team("Barcelona", "Barcelona"), team("Sevilla", "Sevilla")];
        let opponent = |q: &str| {
            let first = pick_team(q, &teams).unwrap();
            pick_opponent(q, &first, &teams).map(|t| t.name)
        };
        // Either order is the same game.
        let pair = |q: &str| {
            let first = pick_team(q, &teams).unwrap().name;
            let mut both = vec![first, opponent(q).unwrap_or_default()];
            both.sort();
            both
        };
        assert_eq!(pair("cómo acabó el último Sevilla vs Barça"), vec!["Barcelona".to_string(), "Sevilla".to_string()]);
        assert_eq!(pair("who won the last madrid barca game"), vec!["Barcelona".to_string(), "Real Madrid".to_string()]);
        assert_eq!(pair("resultado del Atleti contra el Madrid"), vec!["Atlético Madrid".to_string(), "Real Madrid".to_string()]);
        assert_eq!(pick_team("atletico madrid next game", &teams).unwrap().name, "Atlético Madrid");
        assert_eq!(opponent("how did Barcelona do last night"), None);
        assert!(game_involves("Real Madrid at Barcelona", &team("Real Madrid", "Real Madrid")));
        assert!(!game_involves("Barcelona at Atlético Madrid", &team("Real Madrid", "Real Madrid")));
    }

    /// Typed in a hurry, as a friend did (2026-10-09): the careful spelling was
    /// answered from the data and these fell through to "could not verify".
    #[test]
    fn a_question_typed_in_a_hurry_is_still_a_sports_question() {
        let teams = vec![team("Real Madrid", "Real Madrid"), team("Atlético Madrid", "Atlético"), team("Barcelona", "Barcelona")];
        assert_eq!(ask_kind("com va el amdrid en la liga"), Some(Ask::TeamStatus));
        assert_eq!(pick_team("com va el amdrid en la liga", &teams).unwrap().name, "Real Madrid");
        assert_eq!(ask_kind("tell me nbas standing"), Some(Ask::Standings));
        assert_eq!(league_named("tell me nbas standing"), Some(("basketball", "nba", "NBA")));
        assert_eq!(pick_team("how is barcleona doing", &teams).unwrap().name, "Barcelona");
        assert_eq!(ask_kind("how is barcleona doing"), Some(Ask::TeamStatus));
    }

    #[test]
    fn a_slip_is_one_letter_and_short_words_get_none() {
        assert!(same_word("amdrid", "madrid"), "two letters swapped");
        assert!(same_word("barcleona", "barcelona"));
        assert!(same_word("liverpol", "liverpool"), "one missing");
        assert!(same_word("standing", "standings") && same_word("nbas", "nba"), "an s more or less");
        assert!(!same_word("enter", "inter"), "short words must match exactly");
        assert!(!same_word("madrid", "mardid2x"), "more than one slip");
        assert!(!same_word("as", "a"));
        assert_eq!(ask_kind("tell me about sivers semiconductors"), None);
        assert_eq!(ask_kind("what is the capital of portugal"), None);
    }

    #[test]
    fn the_newest_game_wins_whatever_order_espn_sends() {
        let data = serde_json::json!({"events": [
            {"date": "2026-09-27T19:00Z", "name": "A at B", "competitions": [{"status": {"type": {"completed": true}},
              "competitors": [{"team": {"displayName": "B"}, "score": {"displayValue": "2"}}, {"team": {"displayName": "A"}, "score": {"displayValue": "1"}}]}]},
            {"date": "2026-08-22T19:00Z", "name": "C at B", "competitions": [{"status": {"type": {"completed": true}}, "competitors": []}]},
            {"date": "2026-10-11T19:00Z", "name": "B at D", "competitions": [{"status": {"type": {"completed": false}}, "competitors": []}]}
        ]});
        let games = parse_espn_schedule(&data);
        let last = games.iter().filter(|g| g.completed).max_by_key(|g| g.when).unwrap();
        assert_eq!(last.name, "A at B");
        assert_eq!(last.score, "B 2 – A 1");
        assert!(!games[2].completed);
    }

    #[test]
    fn espn_times_without_seconds_are_read() {
        let t = parse_espn_time("2026-10-11T19:00Z").unwrap();
        assert_eq!((t.year(), t.month() as u8, t.day(), t.hour()), (2026, 10, 11, 19));
    }

    /// Asked by Hector (2026-10-13), each answered with the NBA table.
    #[test]
    fn games_coming_up_are_not_the_table() {
        assert_eq!(ask_kind("what nba games are there this weekend"), Some(Ask::Fixtures));
        assert_eq!(ask_kind("not the standings like the games this weekend and american football games too"), Some(Ask::Fixtures));
        assert_eq!(ask_kind("¿qué partidos de la liga hay este finde?"), Some(Ask::Fixtures));
        assert_eq!(ask_kind("nba games tonight"), Some(Ask::Fixtures));
        assert_eq!(ask_kind("tell me nbas standing"), Some(Ask::Standings));
        assert_eq!(ask_kind("who won the game last night"), Some(Ask::LastResult));
        let both: Vec<&str> = leagues_named("the nba games this weekend and american football games too").into_iter().map(|l| l.1).collect();
        assert_eq!(both, vec!["nba", "nfl"]);
        assert_eq!(league_named("tell me the basketball games for this weekend").map(|l| l.1), Some("nba"));
    }

    #[test]
    fn data_for_another_question_does_not_stand_in() {
        assert_eq!(ask_kind("who is top scorer in la liga this season"), None);
        let liga: Vec<String> = vec!["La Liga".into(), "laliga".into(), "liga espanola".into()];
        assert!(words_besides("who is top scorer in la liga this season", &liga) > 1);
        assert!(words_besides("LaLiga top scorer", &liga) > 1);
        assert_eq!(words_besides("la liga", &liga), 0);
        assert_eq!(words_besides("la liga hoy", &liga), 1);
    }

    #[test]
    fn the_days_asked_are_read() {
        let tuesday = Date::from_calendar_date(2026, Month::October, 13).unwrap();
        let day = |d: u8| Date::from_calendar_date(2026, Month::October, d).unwrap();
        assert_eq!(coming_days_from("games this weekend", tuesday), Some((day(16), day(18))));
        assert_eq!(coming_days_from("partidos del finde", day(17)), Some((day(17), day(18))));
        assert_eq!(coming_days_from("nba tonight", tuesday), Some((tuesday, tuesday)));
        assert_eq!(coming_days_from("partidos de mañana", tuesday), Some((day(14), day(14))));
        assert_eq!(coming_days_from("who won the nba title", tuesday), None);
    }

    /// A game at 01:30 here on Saturday is Friday night's in America.
    #[test]
    fn a_late_game_belongs_to_the_evening_before() {
        let game = |when: &str, name: &str| Game { when: parse_espn_time(when).unwrap(), name: name.into(), score: String::new(), completed: false };
        let friday = Date::from_calendar_date(2026, Month::October, 16).unwrap();
        let games = vec![game("2026-10-17T00:30Z", "late"), game("2026-10-16T18:00Z", "early"), game("2026-10-15T23:00Z", "thursday")];
        let kept: Vec<String> = games_on_evenings(games, friday, friday).into_iter().map(|g| g.name).collect();
        assert_eq!(kept, vec!["early", "late"]);
    }

    #[test]
    fn a_short_name_that_is_an_everyday_word_needs_its_league() {
        let bills = Team { name: "Buffalo Bills".into(), short: "Bills".into(), id: "2".into(), sport: "football", league: "nfl", league_name: "NFL" };
        let teams = vec![bills];
        assert!(pick_team("when are my next bills due", &teams).is_none());
        assert_eq!(pick_team("when do the bills play next in the nfl", &teams).unwrap().name, "Buffalo Bills");
        assert_eq!(pick_team("when do the buffalo bills play next", &teams).unwrap().name, "Buffalo Bills");
    }

    #[test]
    fn a_table_is_read_with_points() {
        let data = serde_json::json!({"children": [{"name": "LaLiga", "standings": {"entries": [
            {"team": {"displayName": "Barcelona"}, "stats": [{"name": "points", "displayValue": "21"}]},
            {"team": {"displayName": "Atlético Madrid"}, "stats": [{"name": "points", "displayValue": "16"}]}
        ]}}]});
        assert_eq!(parse_espn_standings(&data), vec!["1. Barcelona, 21 points", "2. Atlético Madrid, 16 points"]);
    }
}
