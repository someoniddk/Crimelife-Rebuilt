//! Who one can play: Eric, or Franky, who looks like the player of Crimelife 2.
//!
//! Both hang on the same joints, and only the one that was chosen is shown.
//! Whoever is not played is the friend of the one who is, and the two change
//! places in the story.

use bevy::prelude::*;

use crate::library::Library;
use crate::player::Headgear;
use crate::progress::Progress;
use crate::rig::{Outfit, Shape, Sockets};
use crate::vehicles::{Rider, Stranger, Vehicle};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Hero {
    #[default]
    Eric,
    Franky,
}

/// The pieces in a wardrobe. The third is headgear for Eric and shoes for
/// Franky, whose hair is a part of his body.
pub const TORSO: usize = 0;
pub const LEGS: usize = 1;
pub const SHOES: usize = 2;

pub const HEADGEAR: [&str; 5] = ["None", "Cap", "Hat", "Glasses", "Spikes"];

impl Hero {
    pub const ALL: [Self; 2] = [Self::Eric, Self::Franky];

    pub fn name(self) -> &'static str {
        match self {
            Self::Eric => "Eric",
            Self::Franky => "Franky",
        }
    }

    pub fn named(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|hero| hero.name() == name)
    }

    pub fn friend(self) -> Self {
        match self {
            Self::Eric => Self::Franky,
            Self::Franky => Self::Eric,
        }
    }

    /// His picture in the menu, with its width and height.
    pub fn portrait(self) -> (&'static str, Vec2) {
        match self {
            Self::Eric => ("hero_eric", Vec2::new(498.0, 629.0)),
            Self::Franky => ("hero_franky", Vec2::new(160.0, 281.0)),
        }
    }

    /// How many of each piece of clothing there are.
    pub fn wardrobe(self) -> [usize; 3] {
        match self {
            Self::Eric => [9, 6, HEADGEAR.len()],
            Self::Franky => [16, 12, 7],
        }
    }

    /// What he wears in a new game.
    pub fn first_clothes(self) -> [usize; 3] {
        match self {
            Self::Eric => [0; 3],
            // `upperclothes`, `lowerclothes` and `shoes` of Crimelife 2.
            Self::Franky => [11, 6, 1],
        }
    }

    pub fn texture(self, piece: usize, number: usize) -> String {
        let name = match (self, piece) {
            (Self::Eric, TORSO) => "s_tex_plbody",
            (Self::Eric, _) => "s_tex_pllegs",
            (Self::Franky, TORSO) => "fk_body",
            (Self::Franky, LEGS) => "fk_legs",
            (Self::Franky, _) => "fk_shoes",
        };
        format!("{name}_{number}")
    }

    /// The story is written for Eric; in Franky's the two change places.
    pub fn tell(self, text: &str) -> String {
        if self == Self::Eric {
            return text.to_string();
        }
        let [eric, franky] = Self::ALL.map(Self::name);
        let parts: Vec<String> =
            text.split(eric).map(|part| part.replace(franky, eric)).collect();
        parts.join(franky)
    }

    /// The material of his first clothes.
    pub fn first(self, library: &mut Library, piece: usize) -> Handle<StandardMaterial> {
        library.solid(&self.texture(piece, self.first_clothes()[piece]))
    }

    /// His figure for `spawn_figure`.
    pub fn outfit(self, library: &mut Library) -> Outfit {
        let body = self.first(library, TORSO);
        let legs = self.first(library, LEGS);
        if self == Self::Franky {
            let mut part = |model: &str, material: &Handle<StandardMaterial>| -> Shape {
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
        const S: f32 = 6.4;
        let mut part = |model: &str, height: f32, offset: [f32; 3], material: &Handle<_>| {
            (library.part(model, [S, S, height], offset), material.clone())
        };
        Outfit {
            torso: ["body0", "body1", "body2"]
                .map(|model| part(model, S, [0.1, 0.0, 0.0], &body))
                .to_vec(),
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

    /// Shoes that are not a part of the shins.
    pub fn put_on_shoes(self, commands: &mut Commands, library: &mut Library, sockets: &Sockets) {
        if self == Self::Eric {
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

/// Everything below this shows one of the two, and is only seen if that is the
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

/// Find the jackets, trousers and shoes of the player among everything new.
#[allow(clippy::type_complexity)]
pub fn mark_clothes(
    mut commands: Commands,
    mut library: Library,
    new: Query<(Entity, &MeshMaterial3d<StandardMaterial>), Added<MeshMaterial3d<StandardMaterial>>>,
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
    mut pieces: Query<(&mut Cloth, &mut MeshMaterial3d<StandardMaterial>)>,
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
        for hero in Hero::ALL {
            assert_eq!(hero.friend().friend(), hero);
            assert_eq!(Hero::named(hero.name()), Some(hero));
        }
    }

    #[test]
    fn both_have_all_of_their_clothes() {
        let textures = crate::modelfmt::asset_root().join("textures");
        for hero in Hero::ALL {
            let pieces = if hero == Hero::Eric { 2 } else { 3 };
            for piece in 0..pieces {
                assert!(hero.first_clothes()[piece] < hero.wardrobe()[piece]);
                for number in 0..hero.wardrobe()[piece] {
                    let file = textures.join(format!("{}.png", hero.texture(piece, number)));
                    assert!(file.exists(), "{file:?}");
                }
            }
            assert!(textures.join(format!("{}.png", hero.portrait().0)).exists());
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
