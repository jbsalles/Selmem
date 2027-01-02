// Fixed slots, with the same salience schedule and routine observations in all siblings.
pub const CASES: &str = include_str!("cases.txt");
pub const LIVES: &str = "ABCDE";
pub fn cases() -> Vec<Vec<&'static str>> {
    let rows: Vec<_> = CASES
        .trim()
        .split("\n\n")
        .map(|s| s.lines().collect::<Vec<_>>())
        .collect();
    assert_eq!(rows.len(), 12);
    assert!(rows.iter().all(|r| r.len() == 8));
    rows
}
pub fn pair(row: &[&'static str], life: char) -> [&'static str; 2] {
    match life {
        'A' => [row[2], row[3]],
        'B' => [row[2], row[5]],
        'C' => [row[4], row[3]],
        'D' => [row[4], row[5]],
        'E' => [row[6], row[7]],
        _ => unreachable!(),
    }
}
const PEOPLE: [&str; 12] = [
    "Nora", "Ali", "Luc", "Iris", "Lou", "Otis", "Elena", "Ada", "Sam", "Max", "Asha", "Lin",
];
const PLACES: [&str; 12] = [
    "post office",
    "art school",
    "bike shop",
    "public library",
    "harbour",
    "garden club",
    "youth theatre",
    "museum",
    "market hall",
    "tram depot",
    "old mill",
    "dance studio",
];
const JOBS:[&str;16]=[
"I checked the names on the delivery slip and found that we had paid twice for the same order.",
"I tried to repair a loose cabinet door but the screws were missing and the shop was already closed.",
"We planned the annual picnic until someone reminded us that the field was booked for the entire weekend.",
"I spent an hour finding a lost key which turned up in the pocket of my old brown jacket.",
"I promised to look after the plants during the holidays and borrowed a spare key from the caretaker.",
"The painters finished early but left a pile of empty cans in the doorway and a stain on the wall.",
"I helped the apprentices price the remaining stock and found three crates that had never been entered in the ledger.",
"A neighbour asked me to collect a parcel on the way home and offered me a slice of apple cake.",
"I changed the order of the afternoon visits when the first two families cancelled and a school group arrived early.",
"We discussed the lighting budget and the cost of replacing all the curtains in the room facing the street.",
"I set aside a stack of old posters for the exhibition and found a signed photograph that nobody recognised.",
"Someone left a bag on the bench outside and I had to wait until the owner returned from lunch.",
"The rehearsal ran late and we had to move the last meeting to a quiet corner of the cafe.",
"I was sure the booking had been confirmed but the receptionist showed me a cancellation in the register.",
"A visitor returned the missing ticket and explained that the street map on the back was out of date.",
"I sketched the view from the upstairs window while waiting for the rain to stop and the bus to arrive."];
const AFTER:[&str;8]=[
"That evening I discovered that my notebook contained the wrong date. I called back to correct my mistake.",
"We agreed to try again next week. On the way out I finally returned the book I had borrowed last month.",
"I was pleased with the result until the manager phoned to say that the original plan had changed again.",
"At first I blamed the new assistant. After reading the earlier correspondence I went back to apologise.",
"I sent a brief report to the committee and kept a copy in the drawer where we store the receipts.",
"The rest of the shift went quietly. We shared a pot of tea and talked about the coming winter.",
"I had to leave before we finished because my sister needed help bringing her old bicycle back from the station.",
"Later I ran into the same group at the bakery. They were still arguing about who should pay for lunch."];
#[clippy::msrv = "1.75"]
pub fn event(q: usize, i: usize, focus: Option<(usize, &str)>) -> String {
    let mut x = (q as u64 + 1) * 1_000_003 + i as u64;
    let mut pick = |n: usize| {
        x = x.wrapping_mul(6364136223846793005).wrapping_add(1);
        (x >> 32) as usize % n
    };
    let person = PEOPLE[pick(12)];
    let place = PLACES[pick(12)];
    let action = JOBS[pick(16)];
    let tail = AFTER[pick(8)];
    let setting = SETTINGS[q][focus.map_or(i % 2, |f| f.0)];
    let start = focus.map_or(action, |f| f.1);
    let start = if focus.is_some() || i % 31 == 0 {
        format!("My {setting} notebook: {start}")
    } else {
        start.to_owned()
    };
    format!("{start} I met {person} at the {place} around {} that day. We had only {} minutes before the next appointment and there were {} people waiting in the corridor. {tail} My diary for the following week was already full, so I asked {person} to call me if anything else came up.",pick(11)+1,pick(55)+5,pick(14)+1)
}
// Shared incidental setting words, also used on unrelated appointments.
// No prompt, mechanism labels or solution enters the pre-commission book.
pub const SETTINGS: [[&str; 2]; 12] = [
    ["gallery", "floor"],
    ["rehearsal", "outdoor"],
    ["bin", "bag"],
    ["theatre", "wall"],
    ["stage", "route"],
    ["campsite", "water"],
    ["invitation", "paper"],
    ["rain", "camper"],
    ["wind", "display"],
    ["card", "symbols"],
    ["reader", "picture"],
    ["greenhouse", "planting"],
];
