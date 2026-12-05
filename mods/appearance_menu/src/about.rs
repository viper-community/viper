//! What the menu says about each section.

const ABOUT: &[(&str, &str)] = &[
    ("Tops", "T-shirts, shirts, hoodies and other things worn on the upper body."),
    ("Outerwear", "Jackets, coats, vests and capes, worn over a top."),
    ("Bottoms", "Pants, shorts, skirts, leggings and tights."),
    ("Full outfits", "Pieces that cover the whole body: dresses, swimsuits, costumes. They replace tops and bottoms."),
    ("Underwear", "Bras, underwear, lingerie and socks."),
    ("Footwear", "Shoes and boots."),
    ("Armor", "Body armor for the torso, arms and legs."),
    ("Headwear", "Hats, helmets, bandanas, headphones and wigs."),
    ("Eyewear", "Sunglasses, glasses and goggles."),
    ("Face wear", "Masks and face wraps."),
    ("Hands", "Gloves."),
    ("Jewelry", "Necklaces, rings, watches, bracelets, piercings and body chains."),
    ("Bags", "Backpacks, straps, loot bags and parachutes."),
    ("Belts", "Belt buckles and things hung on a belt."),
    ("Gear", "Holsters, gun straps, slings, cameras and lights."),
    ("Extras", "Small things: badges, pins, patches, tags, neckwear, towels, aprons."),
    ("Special", "Parts the game uses behind the scenes: ready-made settings, wounds, mannequins, layers of dirt. Many show nothing on their own."),
    ("Other", "Pieces of a kind the mod has no section for."),
    ("Custom", "Kinds you gave your own name."),
    ("Unnamed", "Kinds the mod knows nothing about. Try one on and give it a name."),
    ("Body parts", "The body itself: head, eyes, teeth, upper and lower body, nails, nipples, genitals."),
    ("Body shape", "How big or muscular each part of the body is. Each entry is one size of that part."),
    ("Hair", "Hair on the head, face and body. The style and the color of the same hair are side by side."),
    ("Makeup", "Makeup for the face, eyes, lips and body."),
    ("Skin", "Skin tone, tan, freckles, dirt, water and other layers on the skin."),
    ("Marks", "Blood, bruises, scars, cuts, body paint and wounds drawn on the skin."),
    ("Tattoos", "Tattoos by place: where on the body, then which side."),
    ("Piercings", "Piercings that are part of the body."),
    ("Body parts / Nipples", "Both shapes and the skin color of nipples. Only for grown-up characters."),
    ("Body parts / Genitals", "Shapes, hair and hair color. Only for grown-up characters, and only if the lower body has room for them."),
    ("Body parts / Teeth", "Shape, grills, plaque and ready-made settings of the teeth."),
    ("Body parts / Eyes", "Eyeballs give the color. Eye caps are the lids around them."),
    ("Body parts / Head", "Whole heads: another head is another face."),
    ("Body parts / Upper body", "The skin and shape of the torso and arms under the clothes."),
    ("Body parts / Lower body", "The skin and shape of the hips and legs under the clothes."),
    ("Body parts / Nails", "Fingernails and toenails."),
    ("Body shape / Overall", "Size settings for the whole body at once."),
    ("Body shape / Other", "Size settings the game has no names for."),
    ("Hair / Head hair", "Hairstyles, hair color, color of the skin under short hair, and hair accessories."),
    ("Hair / Eyebrows", "Eyebrow hair, its color, and eyebrow makeup."),
    ("Hair / Eyelashes", "Eyelashes, their color, and lash makeup."),
    ("Skin / Skin tone", "The color of all skin. Pick the one that matches the head."),
    ("Skin / Tan", "Suntan, sunburn, spray tan and peeling skin."),
    ("Skin / Wet", "Water, oil and lotion: makes the skin shiny."),
    ("Skin / Dirt", "Dirt and mud on the skin."),
    ("Skin / Pigment", "Freckles, moles, liver spots, mottling and vitiligo."),
    ("Skin / Other marks", "Skin layers without a name. A set is the same mark for the head, body and legs."),
    ("Marks / Dead body", "Marks the game puts on dead people."),
    ("Special / Presets", "Ready-made settings for other parts. Most show nothing on their own."),
    ("Special / Wounds", "Open wounds on parts of the body."),
    ("Special / Dirt and paint", "Layers of dirt and paint on clothes."),
    ("Tattoos / Any place", "Tattoos whose place the mod couldn't find out."),
];

/// What to say about the section at `place`, with steps parted by `" / "`.
pub fn section(place: &str) -> &'static str {
    let mut p = place;
    loop {
        if let Some(a) = ABOUT.iter().find(|a| a.0 == p) {
            return a.1;
        }
        match p.rsplit_once(" / ") {
            Some((up, _)) => p = up,
            None => return "",
        }
    }
}

const NPCS: &[(&str, &str)] = &[
    ("Main characters", "The main characters as NPC models."),
    ("Story characters", "Everyone with a name in the story."),
    ("Men", "Men you meet in the streets, by who they are and how rich they look."),
    ("Women", "Women you meet in the streets, by who they are and how rich they look."),
    ("Workers: men", "Men at work: police, drivers, shop and bar staff, guards."),
    ("Workers: women", "Women at work: police, drivers, shop and bar staff, guards."),
    ("Gangs: men", "Gang members."),
    ("Gangs: women", "Gang members."),
    ("Mission: men", "Men made for one mission. The name is the game's short name of the mission."),
    ("Mission: women", "Women made for one mission. The name is the game's short name of the mission."),
    ("Extras", "People from discoveries, puzzles and secrets, by the game's short names."),
    ("Unnamed: men", "Men whose names the game doesn't keep. Numbered; those with most outfits come first."),
    ("Unnamed: women", "Women whose names the game doesn't keep. Numbered; those with most outfits come first."),
    ("Unnamed: workers, men", "Men at work whose names the game doesn't keep."),
    ("Unnamed: workers, women", "Women at work whose names the game doesn't keep."),
    ("Unnamed: story men", "Men from story scenes whose names the game doesn't keep."),
    ("Unnamed: story women", "Women from story scenes whose names the game doesn't keep."),
    ("Unnamed: other", "Models that fit no other section."),
    ("Mammals", "Dogs, cats, deer, bears, big cats, dolphins and more."),
    ("Birds", "All birds. They may not be able to fly while you play them."),
    ("Fish and sea", "Fish and sea animals. They may need water to move."),
    ("Reptiles", "Alligators, snakes, turtles and lizards."),
    ("Amphibians", "Frogs and toads."),
    ("Crabs", "Crabs."),
    ("Insects", "Insects."),
    ("Other", "Models that fit no other section."),
];

pub fn npcs(section: &str) -> &'static str {
    NPCS.iter().find(|n| n.0 == section).map_or("", |n| n.1)
}
