//! Who one can play: Eric, or Franky, who looks like the player of Crimelife 2.
//! Behind a hidden button of the menu wait Dominic Binnibon and Jango Gomez of
//! Miami Traffic 3, cheetahs on the body of Eric (`tools/make_friends.py` and
//! `tools/make_playable.py`), who share their clothes with him.
//!
//! All hang on the same joints, and only the one that was chosen is shown.
//! Eric and Franky are friends, and change places in the story; to the other
//! two Franky is what he is to Eric.

use bevy::prelude::*;

#[cfg(feature = "vr")]
use crate::gore::Limb;
use crate::companions::tail_at;
use crate::library::Library;
use crate::paint::Paint;
use crate::player::{Headgear, Player, PlayerState};
use crate::progress::Progress;
use crate::rig::{Outfit, Shape, Sockets};
use crate::steps::Stepped;
use crate::vehicles::{Rider, Stranger, Vehicle};
use crate::weapons::WeaponKind;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Hero {
    #[default]
    Eric,
    Franky,
    Binnibon,
    Gomez,
}

/// The pieces in a wardrobe. The third is shoes for Franky, whose hair is a
/// part of his body, and headgear for the others.
pub const TORSO: usize = 0;
pub const LEGS: usize = 1;
pub const SHOES: usize = 2;

/// How many shirts and trousers are Eric's own.
const ERICS: [usize; 2] = [9, 6];
/// Of Eric's body, and of everything that was made for it.
const S: f32 = 6.4;

pub const HEADGEAR: [&str; 5] = ["None", "Cap", "Hat", "Glasses", "Spikes"];

impl Hero {
    pub const ALL: [Self; 4] = [Self::Eric, Self::Franky, Self::Binnibon, Self::Gomez];
    /// Whom the menu offers, and whom behind its hidden button.
    pub const CRIMELIFE: [Self; 2] = [Self::Eric, Self::Franky];
    pub const MIAMI: [Self; 2] = [Self::Binnibon, Self::Gomez];

    pub fn name(self) -> &'static str {
        match self {
            Self::Eric => "Eric",
            Self::Franky => "Franky",
            Self::Binnibon => "Binnibon",
            Self::Gomez => "Gomez",
        }
    }

    /// What the pictures of the cheetahs begin with; `None` for the others.
    pub fn cheetah(self) -> Option<&'static str> {
        match self {
            Self::Eric | Self::Franky => None,
            Self::Binnibon => Some("friend_binnibon"),
            Self::Gomez => Some("friend_gomez"),
        }
    }

    pub fn named(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|hero| hero.name() == name)
    }

    /// Whom the missions of the story are for.
    pub fn friend(self) -> Self {
        match self {
            Self::Franky => Self::Eric,
            _ => Self::Franky,
        }
    }

    /// His picture in the menu, with its width and height.
    pub fn portrait(self) -> (&'static str, Vec2) {
        match self {
            Self::Eric => ("hero_eric", Vec2::new(498.0, 629.0)),
            Self::Franky => ("hero_franky", Vec2::new(160.0, 281.0)),
            Self::Binnibon => ("hero_binnibon", Vec2::new(239.0, 630.0)),
            Self::Gomez => ("hero_gomez", Vec2::new(239.0, 630.0)),
        }
    }

    /// How many of each piece of clothing there are.
    pub fn wardrobe(self) -> [usize; 3] {
        match self {
            Self::Franky => [16, 12, 7],
            // Eric's, then Binnibon's and Gomez's.
            _ => [ERICS[TORSO] + 2, ERICS[LEGS] + 2, HEADGEAR.len()],
        }
    }

    /// What he wears in a new game.
    pub fn first_clothes(self) -> [usize; 3] {
        match self {
            Self::Eric => [0; 3],
            // `upperclothes`, `lowerclothes` and `shoes` of Crimelife 2.
            Self::Franky => [11, 6, 1],
            Self::Binnibon => [ERICS[TORSO], ERICS[LEGS], 0],
            Self::Gomez => [ERICS[TORSO] + 1, ERICS[LEGS] + 1, 0],
        }
    }

    pub fn texture(self, piece: usize, number: usize) -> String {
        if self == Self::Franky {
            let name = ["fk_body", "fk_legs", "fk_shoes"][piece.min(SHOES)];
            return format!("{name}_{number}");
        }
        // Whose of the two it is, if it is not Eric's.
        let theirs = ERICS.get(piece).and_then(|erics| number.checked_sub(*erics));
        let owner = theirs.map(|theirs| Self::MIAMI[theirs.min(1)]);
        if piece != TORSO {
            return match owner.and_then(Self::cheetah) {
                Some(owner) => format!("{owner}_legs"),
                None => format!("s_tex_pllegs_{number}"),
            };
        }
        // A shirt has the skin or the fur of who wears it on its picture.
        match (self.cheetah(), owner) {
            (None, None) => format!("s_tex_plbody_{number}"),
            (None, Some(owner)) => format!("eric_body_{}", owner.name().to_lowercase()),
            (Some(me), None) => format!("{me}_body_{number}"),
            (Some(me), Some(owner)) if owner == self => format!("{me}_body"),
            (Some(me), Some(owner)) => format!("{me}_body_{}", owner.name().to_lowercase()),
        }
    }

    /// The story is written for Eric; in Franky's the two change places.
    pub fn tell(self, text: &str) -> String {
        let [eric, franky] = Self::CRIMELIFE.map(Self::name);
        if self != Self::Franky {
            return text.replace(eric, self.name());
        }
        let parts: Vec<String> =
            text.split(eric).map(|part| part.replace(franky, eric)).collect();
        parts.join(franky)
    }

    /// The material of his first clothes.
    pub fn first(self, library: &mut Library, piece: usize) -> Handle<Paint> {
        library.solid(&self.texture(piece, self.first_clothes()[piece]))
    }

    /// His figure for `spawn_figure`.
    pub fn outfit(self, library: &mut Library) -> Outfit {
        let body = self.first(library, TORSO);
        let legs = self.first(library, LEGS);
        if self == Self::Franky {
            let mut part = |model: &str, material: &Handle<Paint>| -> Shape {
                (library.part(&format!("fk_{model}"), [1.0; 3], [0.0; 3]), material.clone())
            };
            return Outfit {
                torso: vec![part("body", &body)],
                head: Vec::new(),
                hat: None,
                pelvis: Vec::new(),
                arms: ["arm_r", "arm_l"].map(|model| Some(part(model, &body))),
                forearms: ["forearm_r", "forearm_l"].map(|model| Some(part(model, &body))),
                elbow: None,
                thighs: ["thigh_r", "thigh_l"].map(|model| Some(part(model, &legs))),
                shins: ["shin_r", "shin_l"].map(|model| Some(part(model, &legs))),
            };
        }
        let mut part = |model: &str, height: f32, offset: [f32; 3], material: &Handle<_>| {
            (library.part(model, [S, S, height], offset), material.clone())
        };
        // Those of the cheetahs are without his head.
        let torso: &[_] =
            if self == Self::Eric { &["body0", "body1", "body2"] } else { &["friend_body"] };
        Outfit {
            torso: torso.iter().map(|model| part(model, S, [0.1, 0.0, 0.0], &body)).collect(),
            head: Vec::new(),
            hat: None,
            pelvis: vec![part("lowbody", S, [0.1, 0.0, -0.04], &legs)],
            arms: [
                Some(part("ruparm", 6.6, [0.0, 0.7, 0.0], &body)),
                Some(part("luparm", 6.6, [0.0, -0.7, 0.0], &body)),
            ],
            forearms: [
                Some(part("rlowarm", 5.6, [-0.04, 0.81, 0.05], &body)),
                Some(part("llowarm", 5.6, [-0.04, -0.81, 0.05], &body)),
            ],
            // The middle of where his sleeve ends.
            elbow: Some(Vec2::new(-0.65, 1.0)),
            thighs: [
                Some(part("rupleg", 6.0, [0.05, 0.27, 0.0], &legs)),
                Some(part("lupleg", 6.0, [0.05, -0.27, 0.0], &legs)),
            ],
            shins: [
                Some(part("rlowleg", 5.5, [0.0, 0.4, 0.0], &legs)),
                Some(part("llowleg", 5.5, [0.0, -0.4, 0.0], &legs)),
            ],
        }
    }

    /// The shapes of his body that have a head on them, and the same without.
    #[cfg(feature = "vr")]
    pub fn trunks(self, library: &mut Library) -> Vec<[Handle<Mesh>; 2]> {
        let (models, scale, offset): (&[_], _, _) = match self {
            Self::Eric => (&["body0", "body1", "body2"], [S; 3], [0.1, 0.0, 0.0]),
            Self::Franky => (&["fk_body"], [1.0; 3], [0.0; 3]),
            _ => (&[], [S; 3], [0.0; 3]),
        };
        let both = |model: &&str| {
            [library.part(model, scale, offset), library.limb(model, Limb::Trunk, scale, offset)]
        };
        models.iter().map(both).collect()
    }

    /// The upper body with its arms on this gun.
    pub fn aiming(self, library: &mut Library, gun: WeaponKind) -> Vec<Shape> {
        let clothes = self.first(library, TORSO);
        let mut part = |model: &str, scale: f32, offset: [f32; 3]| {
            (library.part(model, [scale; 3], offset), clothes.clone())
        };
        let franky = gun.franky_s_body();
        match self {
            Self::Franky => vec![part(franky, 1.0, [0.0; 3])],
            Self::Eric => {
                gun.aiming_body().iter().map(|model| part(model, S, [0.1, 0.0, 0.0])).collect()
            }
            _ => vec![part(&franky.replace("fk_", "friend_"), S, [0.1, 0.0, 0.0])],
        }
    }

    /// The body and the head for something they do not stand up for: `pose` is
    /// what the models of Franky are called, `erics` are those of Eric and
    /// where they are drawn. Then what is not a piece of clothing.
    pub fn sitting(
        self,
        library: &mut Library,
        pose: &str,
        (erics, scale, offset): (&[String], f32, [f32; 3]),
    ) -> Vec<Shape> {
        let clothes = self.first(library, TORSO);
        let Some(me) = self.cheetah() else {
            if self == Self::Franky {
                let body = library.part(&format!("fk_{pose}_body"), [1.0; 3], [0.0; 3]);
                return vec![(body, clothes)];
            }
            let part = |model: &String| (library.part(model, [scale; 3], offset), clothes.clone());
            return erics.iter().map(part).collect();
        };
        let mut part = |part: &str| library.part(&format!("friend_{pose}_{part}"), [scale; 3], offset);
        let [body, head, ears, tail] = ["body", "head", "ears", "tail"].map(&mut part);
        vec![
            (body, clothes),
            (head, library.solid(&format!("{me}_face"))),
            (ears, library.solid("friend_ears")),
            (tail, library.solid(&format!("{me}_fur"))),
        ]
    }

    /// The head of a cheetah, which is not a part of the body.
    pub fn head(self, library: &mut Library) -> Vec<Shape> {
        let Some(me) = self.cheetah() else { return Vec::new() };
        [("friend_head", format!("{me}_face")), ("friend_ears", "friend_ears".into())]
            .map(|(model, texture)| (library.part(model, [S; 3], [0.0; 3]), library.solid(&texture)))
            .to_vec()
    }

    /// How much further forwards and up than on Eric's something from the
    /// wardrobe sits on this head.
    pub fn hat_offset(self, hat: usize) -> [f32; 3] {
        // The eyes of the cheetahs are higher; hats fit them as they are.
        let glasses = HEADGEAR[hat] == "Glasses";
        if glasses && self.cheetah().is_some() { [0.03, 0.0, 0.085] } else { [0.0; 3] }
    }

    /// The tail of a cheetah, to be moved by `tail_at`.
    pub fn tail(self, library: &mut Library) -> Option<Shape> {
        let fur = library.solid(&format!("{}_fur", self.cheetah()?));
        Some((library.part("friend_tail", [S; 3], [0.3, 0.0, 0.16]), fur))
    }

    /// Shoes that are not a part of the shins.
    pub fn put_on_shoes(self, commands: &mut Commands, library: &mut Library, sockets: &Sockets) {
        if self != Self::Franky {
            return;
        }
        for (knee, model) in sockets.knees.iter().zip(["fk_shoe_r", "fk_shoe_l"]) {
            let Some(knee) = knee else { continue };
            commands.spawn((
                Mesh3d(library.part(model, [1.0; 3], [0.0; 3])),
                MeshMaterial3d(self.first(library, SHOES)),
                Transform::default(),
                ChildOf(*knee),
            ));
        }
    }
}

/// Everything below this shows one of them, and is only seen if that is the
/// one who is played.
#[derive(Component, Clone, Copy)]
#[require(Transform, Visibility)]
pub struct Look(pub Hero);

/// A part of a figure that shows something from the wardrobe.
#[derive(Component, Clone, Copy)]
pub struct Cloth {
    hero: Hero,
    piece: usize,
    worn: usize,
}

/// The tail of a cheetah on the body of the player.
#[derive(Component)]
pub struct PlayerTail;

/// It swings all the time, and rises behind who runs.
pub fn wag_tail(
    mut beat: Local<f32>,
    player: Res<PlayerState>,
    mut tails: Query<&mut Stepped, (With<PlayerTail>, Without<Player>)>,
) {
    *beat += 1.0;
    let speed = if player.down() { 0.0 } else { player.vel.length() };
    let swing = (*beat * 0.1).sin() * 16.0 + (*beat * 0.45).sin() * speed * 2.0;
    for mut tail in &mut tails {
        tail.set(tail_at(swing, speed * 5.0));
    }
}

/// Find the jackets, trousers and shoes of the player among everything new.
#[allow(clippy::type_complexity)]
pub fn mark_clothes(
    mut commands: Commands,
    mut library: Library,
    new: Query<(Entity, &MeshMaterial3d<Paint>), Added<MeshMaterial3d<Paint>>>,
    parents: Query<&ChildOf>,
    looks: Query<&Look>,
) {
    for (entity, material) in &new {
        let look = parents.iter_ancestors(entity).find_map(|above| looks.get(above).ok());
        let Some(Look(hero)) = look.copied() else { continue };
        let piece = [TORSO, LEGS, SHOES]
            .into_iter()
            .find(|piece| hero.first(&mut library, *piece) == material.0);
        if let Some(piece) = piece {
            let worn = hero.first_clothes()[piece];
            commands.entity(entity).insert(Cloth { hero, piece, worn });
        }
    }
}

/// Show who is played. On a bike that the player does not ride sits a
/// townsperson, not the player's double.
#[allow(clippy::type_complexity)]
pub fn show_hero(
    progress: Res<Progress>,
    riders: Query<&Rider>,
    vehicles: Query<&Vehicle>,
    mut looks: Query<(&Look, &ChildOf, &mut Visibility), Without<Stranger>>,
    mut strangers: Query<(&ChildOf, &mut Visibility), (With<Stranger>, Without<Look>)>,
) {
    let stranger_rides = |parent: &ChildOf| {
        riders
            .get(parent.parent())
            .is_ok_and(|rider| !vehicles.get(rider.0).is_ok_and(Vehicle::driven_by_player))
    };
    let show = |shown: bool| if shown { Visibility::Inherited } else { Visibility::Hidden };
    for (look, parent, mut visibility) in &mut looks {
        let shown = look.0 == progress.hero && !stranger_rides(parent);
        visibility.set_if_neq(show(shown));
    }
    for (parent, mut visibility) in &mut strangers {
        visibility.set_if_neq(show(stranger_rides(parent)));
    }
}

/// Dress the player in what is in the wardrobe.
pub fn wear_clothes(
    progress: Res<Progress>,
    mut library: Library,
    mut pieces: Query<(&mut Cloth, &mut MeshMaterial3d<Paint>)>,
    mut hats: Query<(&Headgear, &mut Visibility)>,
) {
    for (hat, mut visibility) in &mut hats {
        visibility.set_if_neq(if hat.0 == progress.clothes[2] {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        });
    }
    for (mut cloth, mut material) in &mut pieces {
        let Cloth { hero, piece, worn } = *cloth;
        let choice = if hero == progress.hero {
            progress.clothes[piece].min(hero.wardrobe()[piece] - 1)
        } else {
            hero.first_clothes()[piece]
        };
        if choice != worn {
            material.0 = library.solid(&hero.texture(piece, choice));
            cloth.worn = choice;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_two_change_places_in_franky_s_story() {
        let text = "Eric, go to Franky's house. Bruno knows Eric.";
        assert_eq!(Hero::Eric.tell(text), text);
        assert_eq!(Hero::Franky.tell(text), "Franky, go to Eric's house. Bruno knows Franky.");
        for hero in Hero::CRIMELIFE {
            assert_eq!(hero.friend().friend(), hero);
        }
        for hero in Hero::ALL {
            assert_eq!(Hero::named(hero.name()), Some(hero));
            assert_ne!(hero.friend(), hero);
        }
        // To the two from Miami, Franky is who he is to Eric.
        assert_eq!(Hero::Gomez.friend(), Hero::Franky);
        assert_eq!(Hero::Gomez.tell(text), "Gomez, go to Franky's house. Bruno knows Gomez.");
    }

    #[test]
    fn all_have_all_of_their_clothes() {
        let textures = crate::modelfmt::asset_root().join("textures");
        for hero in Hero::ALL {
            let pieces = if hero == Hero::Franky { 3 } else { 2 };
            for piece in 0..pieces {
                assert!(hero.first_clothes()[piece] < hero.wardrobe()[piece]);
                for number in 0..hero.wardrobe()[piece] {
                    let file = textures.join(format!("{}.png", hero.texture(piece, number)));
                    assert!(file.exists(), "{file:?}");
                }
            }
            let (portrait, size) = hero.portrait();
            let found = image::image_dimensions(textures.join(format!("{portrait}.png"))).unwrap();
            assert_eq!((found.0 as f32, found.1 as f32), (size.x, size.y), "{portrait}");
        }
    }

    #[test]
    fn eric_and_the_two_from_miami_wear_the_same_things() {
        let [eric, binnibon, gomez] = [Hero::Eric, Hero::Binnibon, Hero::Gomez];
        assert!(eric.wardrobe() == binnibon.wardrobe() && eric.wardrobe() == gomez.wardrobe());
        // The trousers are the very same, and shirts have their own fur on them.
        for number in 0..eric.wardrobe()[LEGS] {
            assert_eq!(eric.texture(LEGS, number), gomez.texture(LEGS, number));
        }
        let mut shirts: Vec<_> = [eric, binnibon, gomez]
            .into_iter()
            .flat_map(|hero| (0..hero.wardrobe()[TORSO]).map(move |number| hero.texture(TORSO, number)))
            .collect();
        shirts.sort();
        shirts.dedup();
        assert_eq!(shirts.len(), 3 * eric.wardrobe()[TORSO]);
        // What a game saved before says is still what it was.
        assert_eq!(eric.texture(TORSO, 8), "s_tex_plbody_8");
        // They begin in their own.
        let first = |hero: Hero, piece| hero.texture(piece, hero.first_clothes()[piece]);
        assert_eq!(first(binnibon, TORSO), "friend_binnibon_body");
        assert_eq!(first(gomez, LEGS), "friend_gomez_legs");
        assert_eq!(eric.texture(TORSO, gomez.first_clothes()[TORSO]), "eric_body_gomez");
    }

    /// Nobody has two heads.
    #[test]
    fn the_cheetahs_have_a_body_for_everything_and_not_eric_s_head() {
        let cache = crate::modelfmt::load_model_cache();
        let mut bodies = vec!["friend_body".to_string()];
        for gun in WeaponKind::ALL {
            bodies.push(gun.franky_s_body().replace("fk_", "friend_"));
        }
        for pose in ["grapple", "crossbike", "sbbike", "vespa", "jetski"] {
            bodies.push(format!("friend_{pose}_body"));
            for part in ["head", "ears", "tail"] {
                assert!(cache.models.contains_key(&format!("friend_{pose}_{part}")), "{pose} {part}");
            }
        }
        for body in bodies {
            let model = cache.models.get(&body).unwrap_or_else(|| panic!("{body}"));
            assert!(model.verts.len() > 300, "{body}");
            assert!(model.uvs.iter().all(|corner| corner[0] >= 0.49), "{body}");
        }
    }

    #[test]
    fn franky_stands_where_eric_stands() {
        let cache = crate::modelfmt::load_model_cache();
        let height = |model: &str| {
            let heights = cache.models[model].verts.iter().map(|at| at[2]);
            heights.fold((f32::MAX, f32::MIN), |(low, high), z| (low.min(z), high.max(z)))
        };
        use crate::rig::{BODY_HEIGHT, STANDING_WAIST};
        // The hip is 1 above the waist and the knee 7 below it.
        let sole = STANDING_WAIST + 1.0 - 7.0 + height("fk_shoe_r").0;
        assert!((-1.1..1.0).contains(&sole), "soles are {sole} high");
        let top = |model: &str, scale: f32| STANDING_WAIST + BODY_HEIGHT + height(model).1 * scale;
        let (eric, franky) = (top("body1", 6.4), top("fk_body", 1.0));
        assert!((eric - franky).abs() < 2.0, "{eric} and {franky}");
        for side in ["r", "l"] {
            for part in ["arm", "forearm", "thigh", "shin", "shoe"] {
                assert!(cache.models.contains_key(&format!("fk_{part}_{side}")));
            }
        }
    }
}
