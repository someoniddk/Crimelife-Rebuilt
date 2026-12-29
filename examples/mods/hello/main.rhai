// Hello Mod: an example of a Crimelife: Rebuilt script. MODDING.md lists everything
// a script can do.

// Runs once, when the game starts.
set_var("cash_presses", 0);

// A game is being played, new or loaded.
fn on_start() {
    message(`Hello Mod is on in ${city()}! F5: money, F6: helicopter, F7: noon`);
}

// Only for a new game: a little more money to start with.
fn on_new_game() {
    give_money(500);
}

fn on_key(key) {
    if key == "F5" {
        give_money(1000);
        set_var("cash_presses", get_var("cash_presses") + 1);
        message(`+$1,000 (${get_var("cash_presses")} times so far)`);
    } else if key == "F6" {
        if !spawn_vehicle("Helicopter") {
            message("No helicopter indoors");
        }
    } else if key == "F7" {
        set_time(12, 0);
        message("It is noon");
    }
}

fn on_enter_vehicle(name) {
    if name == "Helicopter" {
        message("Space climbs, Left Ctrl descends");
    }
}

fn on_wasted() {
    message("Wasted! Hello Mod pays the hospital for you");
    give_money(200);
}
