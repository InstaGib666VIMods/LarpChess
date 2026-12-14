//! Everything the mod tells the player, in English (the default) and in French (`language = "fr"`
//! in the settings).
//!
//! Written the way the game writes its own help texts: short sentences to the player, the button
//! to press named in them. What a pedestrian says is given without quotation marks: it goes to
//! the subtitles.

use alloc::format;
use alloc::string::String;
use core::sync::atomic::{AtomicBool, Ordering};

use larp_chess_core::game::{Ending, Reason};

/// What a pedestrian answers when asked for a game: its own words, and for a refusal what the
/// player is told of the reason.
pub struct Answers {
    /// It refused a moment ago and is asked again.
    pub again: (&'static str, &'static str),
    pub armed: (&'static str, &'static str),
    pub wanted: (&'static str, &'static str),
    pub hurry: (&'static str, &'static str),
    pub no: (&'static str, &'static str),
    pub yes: &'static str,
}

pub struct Words {
    pub hint: &'static str,
    pub asking: &'static str,
    pub answers: Answers,
    pub not_ready: &'static str,
    pub no_board: &'static str,
    pub accepted: &'static str,
    pub white: &'static str,
    pub black: &'static str,
    pub time_control: &'static str,
    /// Before and after the opponent's rating.
    pub strength: (&'static str, &'static str),
    pub controls: &'static str,
    pub pad_free: &'static str,
    // Why a game is called off.
    pub gone: &'static str,
    pub dead: &'static str,
    pub opponent_hurt: &'static str,
    pub you_hurt: &'static str,
    pub weapon: &'static str,
    pub fled: &'static str,
    pub left: &'static str,
    pub broken: &'static str,
    pub restless: &'static str,
    // During a game.
    pub check_given: &'static str,
    pub thinking: &'static str,
    pub check_received: &'static str,
    pub your_move: &'static str,
    pub cannot: &'static str,
    pub resign_ask: &'static str,
    pub promotion_ask: &'static str,
    // How a pedestrian takes the result, when not as [`Words::result`] has it: what it says.
    /// It lost and takes it badly enough to attack; and what the player is told then.
    pub furious: &'static str,
    pub sore_loser: &'static str,
    /// It lost and walks off in a huff.
    pub sulking: &'static str,
    /// It won and lets the player know.
    pub gloating: &'static str,
    /// The banner's title and text for a result, and what the pedestrian says.
    pub result: fn(Ending) -> (&'static str, &'static str, &'static str),
}

static ENGLISH: Words = Words {
    hint: "Press D-pad Right to challenge this pedestrian to a game of chess.",
    asking: "You challenge the pedestrian to a game of chess.",
    answers: Answers {
        again: ("I already said no.", "This pedestrian has already turned you down. Ask someone else."),
        armed: ("Put that thing away first!", "Pedestrians will not play while you are armed. Holster your weapon first."),
        wanted: ("With the cops on your tail? No thanks.", "Pedestrians will not play while you have a Wanted Level."),
        hurry: ("Sorry, I'm in a hurry.", "This pedestrian is in too much of a hurry to play."),
        no: ("No thanks, not right now.", "The pedestrian turned you down. Ask someone else."),
        yes: "Sure, I've got time for a game.",
    },
    not_ready: "The pedestrian accepts, but the board is not ready yet. Try again in a moment.",
    no_board: "The board could not be displayed. See zrox.log.",
    accepted: "Challenge accepted.",
    white: "You play White: your move.",
    black: "You play Black: your opponent moves first.",
    time_control: "Time control:",
    strength: ("Your opponent's strength: about", "Elo."),
    controls: "Use the D-pad or Left Stick to move the cursor. Press A to pick up a piece, then A again to place it. Press B to put it back. Press Y twice to resign.",
    pad_free: "The controller could not be reserved for the board. Your character will move too.",
    gone: "Your opponent is gone. The game was called off.",
    dead: "Your opponent is dead. The game was called off.",
    opponent_hurt: "Your opponent is under attack. The game was called off.",
    you_hurt: "You are under attack. The game was called off.",
    weapon: "You drew a weapon and scared your opponent away. The game was called off.",
    fled: "Your opponent ran away. The game was called off.",
    left: "Your opponent walked away. The game was called off.",
    broken: "Something went wrong and the game was called off. See zrox.log.",
    restless: "Your opponent is getting restless.",
    check_given: "Check! Your opponent's king is under attack.",
    thinking: "Your opponent is thinking.",
    check_received: "Check! Your king is under attack. Your move.",
    your_move: "Your move.",
    cannot: "You can't do that here.",
    resign_ask: "Resign the game? Press Y again to confirm.",
    promotion_ask: "Use the D-pad to choose what your pawn becomes. Press A to confirm, or B to go back.",
    furious: "You cheated! Nobody beats me like that!",
    sore_loser: "Your opponent is a sore loser.",
    sulking: "Whatever. This game is stupid anyway.",
    gloating: "Too easy. Come back when you've practised.",
    result: english_result,
};

fn english_result(ending: Ending) -> (&'static str, &'static str, &'static str) {
    match ending {
        Ending::PlayerWon(Reason::Checkmate) => ("Checkmate", "You won the game", "Well played. I didn't see that coming."),
        Ending::PlayerWon(Reason::Time) => ("Win on time", "Your opponent ran out of time", "I thought too long. Well played."),
        Ending::PlayerWon(Reason::Resignation) => ("Resignation", "Your opponent resigned the game", "I've seen enough. I resign."),
        Ending::PlayerWon(_) => ("Victory", "You won the game", "Well played."),
        Ending::PlayerLost(Reason::Checkmate) => ("Checkmate", "You lost the game", "Thanks for the game!"),
        Ending::PlayerLost(Reason::Time) => ("Out of time", "You lost on time", "The clock shows no mercy."),
        Ending::PlayerLost(_) => ("Resignation", "You resigned the game", "Another time, maybe."),
        Ending::Draw(Reason::Stalemate) => ("Draw", "Stalemate: no legal move left", "Nobody wins today."),
        Ending::Draw(Reason::Repetition) => ("Draw", "The same position came up three times", "We're going in circles."),
        Ending::Draw(Reason::FiftyMoves) => ("Draw", "Fifty-move rule", "Nobody wins today."),
        Ending::Draw(_) => ("Draw", "Not enough pieces left to checkmate", "Nobody wins today."),
    }
}

static FRENCH: Words = Words {
    hint: "Appuie sur la croix directionnelle droite pour proposer une partie d'échecs à ce passant.",
    asking: "Tu proposes une partie d'échecs au passant.",
    answers: Answers {
        again: ("Je t'ai déjà dit non.", "Ce passant a déjà refusé. Demande à quelqu'un d'autre."),
        armed: ("Range ça d'abord !", "Les passants ne jouent pas tant que tu es armé. Range ton arme d'abord."),
        wanted: ("Avec les flics à tes trousses ? Non merci.", "Les passants ne jouent pas tant que tu es recherché."),
        hurry: ("Désolé, je suis pressé.", "Ce passant est trop pressé pour jouer."),
        no: ("Non merci, pas maintenant.", "Le passant a refusé. Demande à quelqu'un d'autre."),
        yes: "Avec plaisir, j'ai le temps pour une partie.",
    },
    not_ready: "Le passant accepte, mais l'échiquier n'est pas prêt. Réessaie dans un instant.",
    no_board: "L'échiquier n'a pas pu être affiché. Voir zrox.log.",
    accepted: "Défi accepté.",
    white: "Tu as les blancs : à toi de commencer.",
    black: "Tu as les noirs : ton adversaire commence.",
    time_control: "Cadence :",
    strength: ("Niveau de ton adversaire : environ", "Elo."),
    controls: "Déplace le curseur avec la croix ou le stick gauche. Appuie sur A pour prendre une pièce, puis sur A pour la poser. Appuie sur B pour la reposer. Appuie deux fois sur Y pour abandonner.",
    pad_free: "La manette n'a pas pu être réservée à l'échiquier. Ton personnage bouge aussi.",
    gone: "Ton adversaire n'est plus là. La partie est interrompue.",
    dead: "Ton adversaire est mort. La partie est interrompue.",
    opponent_hurt: "Ton adversaire est attaqué. La partie est interrompue.",
    you_hurt: "Tu es attaqué. La partie est interrompue.",
    weapon: "Tu as sorti une arme et fait fuir ton adversaire. La partie est interrompue.",
    fled: "Ton adversaire s'est enfui. La partie est interrompue.",
    left: "Ton adversaire est parti. La partie est interrompue.",
    broken: "Un problème a interrompu la partie. Voir zrox.log.",
    restless: "Ton adversaire s'impatiente.",
    check_given: "Échec ! Le roi adverse est attaqué.",
    thinking: "Ton adversaire réfléchit.",
    check_received: "Échec ! Ton roi est attaqué. À toi de jouer.",
    your_move: "À toi de jouer.",
    cannot: "Impossible ici.",
    resign_ask: "Abandonner la partie ? Appuie encore sur Y pour confirmer.",
    promotion_ask: "Choisis avec la croix ce que devient ton pion. Appuie sur A pour valider, ou sur B pour revenir.",
    furious: "Tu as triché ! Personne ne me bat comme ça !",
    sore_loser: "Ton adversaire est mauvais perdant.",
    sulking: "Peu importe. Ce jeu est idiot de toute façon.",
    gloating: "Trop facile. Reviens quand tu te seras entraîné.",
    result: french_result,
};

fn french_result(ending: Ending) -> (&'static str, &'static str, &'static str) {
    match ending {
        Ending::PlayerWon(Reason::Checkmate) => ("Échec et mat", "Tu as gagné la partie", "Bien joué, je ne l'avais pas vu venir."),
        Ending::PlayerWon(Reason::Time) => ("Victoire au temps", "Ton adversaire n'a plus de temps", "J'ai trop réfléchi. Bien joué."),
        Ending::PlayerWon(Reason::Resignation) => ("Abandon", "Ton adversaire abandonne la partie", "J'en ai assez vu. J'abandonne."),
        Ending::PlayerWon(_) => ("Victoire", "Tu as gagné la partie", "Bien joué."),
        Ending::PlayerLost(Reason::Checkmate) => ("Échec et mat", "Tu as perdu la partie", "Merci pour la partie !"),
        Ending::PlayerLost(Reason::Time) => ("Temps écoulé", "Tu as perdu au temps", "La pendule ne pardonne pas."),
        Ending::PlayerLost(_) => ("Abandon", "Tu as abandonné la partie", "Une autre fois, peut-être."),
        Ending::Draw(Reason::Stalemate) => ("Partie nulle", "Pat : plus aucun coup possible", "Personne ne gagne aujourd'hui."),
        Ending::Draw(Reason::Repetition) => ("Partie nulle", "Même position répétée trois fois", "On tourne en rond."),
        Ending::Draw(Reason::FiftyMoves) => ("Partie nulle", "Règle des cinquante coups", "Personne ne gagne aujourd'hui."),
        Ending::Draw(_) => ("Partie nulle", "Plus assez de pièces pour mater", "Personne ne gagne aujourd'hui."),
    }
}

static IN_FRENCH: AtomicBool = AtomicBool::new(false);

/// Chooses the language, once, when the settings are read.
pub fn set_french(on: bool) {
    IN_FRENCH.store(on, Ordering::Relaxed);
}

/// Whether the messages are in French.
pub fn french() -> bool {
    IN_FRENCH.load(Ordering::Relaxed)
}

/// What the pedestrian says, as the hint box shows it.
pub fn quote(line: &str) -> String {
    if french() {
        format!("Ton adversaire : « {line} »")
    } else {
        format!("Opponent: \"{line}\"")
    }
}

/// The words of the chosen language.
pub fn t() -> &'static Words {
    if IN_FRENCH.load(Ordering::Relaxed) {
        &FRENCH
    } else {
        &ENGLISH
    }
}

/// What the player is told when a game begins: who plays which colour, the clock, and the
/// opponent's strength when it is known (Maia's rating).
pub fn accepted(player_white: bool, minutes: u64, seconds: u64, rating: Option<u32>) -> String {
    let t = t();
    let colour = if player_white { t.white } else { t.black };
    let mut text = format!("{} {colour} {} {minutes} min + {seconds} s.", t.accepted, t.time_control);
    if let Some(rating) = rating {
        text.push_str(&format!(" {} {rating} {}", t.strength.0, t.strength.1));
    }
    text
}
