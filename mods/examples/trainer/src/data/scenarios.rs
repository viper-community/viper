//! Compact GTA VI 1.0.2.1 Scenario catalog (742 scenarios) and 48 curated Animation presets.

pub const SCENARIO_CATS: [(&str, u16); 10] = [
    ("Sitting", 206),
    ("Standing & Idle", 164),
    ("Leaning", 75),
    ("Lying & Lounging", 56),
    ("Carrying Props", 55),
    ("World Props & Machines", 47),
    ("Vehicle Scenarios", 35),
    ("Item Use", 16),
    ("Kneeling, Swim & Action", 38),
    ("Shared, Lite & Dynamic", 50),
];

pub const ANIM_CATS: [&str; 7] = [
    "Dance & Party",
    "Sit & Relax",
    "Smoke & Drink",
    "Lean & Casual",
    "Phone & Tech",
    "Workouts & Exercises",
    "Combat, Guard & Gestures",
];

#[repr(C)]
#[derive(Clone, Copy)]
pub struct ScenarioRec {
    pub hash: u32,
    pub name_off: u32,
    pub name_len: u8,
    pub cat: u8,
    pub _pad: u16,
}

impl ScenarioRec {
    #[inline]
    pub fn name(&self) -> &'static str {
        super::slice(STRINGS, self.name_off, self.name_len as usize)
    }
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct AnimPresetRec {
    pub hash: u32,
    pub name_off: u32,
    pub tag_off: u32,
    pub name_len: u8,
    pub tag_len: u8,
    pub cat: u8,
    pub _pad: u8,
}

impl AnimPresetRec {
    #[inline]
    pub fn name(&self) -> &'static str {
        super::slice(STRINGS, self.name_off, self.name_len as usize)
    }
    #[inline]
    pub fn tag(&self) -> &'static str {
        super::slice(STRINGS, self.tag_off, self.tag_len as usize)
    }
}

static STRINGS: &str = "Carry: Pickup Box 1Carry: Pickup BroomwithdustpanCarry: Pickup ClipboardCarry: Pickup Drill GroundCarry: Pickup Golfball\
\x20HoleCarry: Pickup Golfclub CartCarry: Pickup Golfclub GroundCarry: Pickup Grabberarm Trashbag GroundCarry: Pickup Hamme\
r CounterCarry: Pickup Hedgeclipper GroundCarry: Pickup Hedgetrimmer GroundCarry: Pickup JackhammerCarry: Pickup Leafblo\
wer GroundCarry: Pickup Magazine TableCarry: Pickup Proteinshaker GroundCarry: Pickup PushbroomCarry: Pickup RagCarry: P\
ickup Rake GroundCarry: Pickup Sack ConcreteCarry: Pickup ScannerCarry: Pickup SpraybottleragCarry: Pickup StrawbroomCar\
ry: Pickup Tablet CoffeetableCarry: Pickup Tablet CounterCarry: Pickup Tablet TableCarry: Pickup WateringcanCarry: Picku\
p WeedwackerCarry: Putdown Box 1Carry: Putdown BroomwithdustpanCarry: Putdown ClipboardCarry: Putdown Drill GroundCarry:\
\x20Putdown Drink OnbarCarry: Putdown Drink OntableCarry: Putdown Golfclub CartCarry: Putdown Golfclub GroundCarry: Putdown\
\x20Grabberarm Trashbag GroundCarry: Putdown Hammer CounterCarry: Putdown Hedgeclipper GroundCarry: Putdown Hedgetrimmer Gr\
oundCarry: Putdown JackhammerCarry: Putdown Leafblower GroundCarry: Putdown Magazine TableCarry: Putdown Proteinshaker G\
roundCarry: Putdown PushbroomCarry: Putdown RagCarry: Putdown Rake GroundCarry: Putdown Sack ConcreteCarry: Putdown Scan\
nerCarry: Putdown SpraybottleragCarry: Putdown StrawbroomCarry: Putdown Tablet CoffeetableCarry: Putdown Tablet CounterC\
arry: Putdown Tablet TableCarry: Putdown WateringcanCarry: Putdown WeedwackerItemuse: Lean Wall BackItemuse: Lying Beach\
chair NoarmrestItemuse: Lying Beachchair SunbatheItemuse: Sit ArmchairItemuse: Sit Barstool AtbarItemuse: Sit BenchItemu\
se: Sit Bench AttableItemuse: Sit Bench LeanbackItemuse: Sit Bench NobackItemuse: Sit Chair Attable Feettogether Handsof\
ftableItemuse: Sit Chair Attable Feettogether HandsontableItemuse: Sit Chair LeanbackItemuse: Sit Chair LeanforwardItemu\
se: Sit ChairmuskokaItemuse: Sit LedgeItemuse: Sit StepsCower: Barstool AtbarCower: BeachchairCower: Beachchair FlatCowe\
r: Bus SitCower: ChairCower: Chair AttableKneel: Anglegrinder GroundKneel: Browse BoxKneel: Browse GarbageKneel: Cellpho\
ne CameraKneel: Cellphone Camera SelfieKneel: Hammer GroundKneel: Hammer WallKneel: InspectKneel: Inspect GroundKneel: P\
hotographKneel: Pushups GroundKneel: Scan Box WarehouseshelfKneel: Vomit DrunkKneel: WeedKneel: Weld GroundKneel: Weld W\
allSquat: Browse ToolboxSquat: GroundSwim: Atedgeofpool Deepend FacedownSwim: Atedgeofpool Deepend FaceupSwim: Atedgeofp\
ool Deepend Front DrinkSwim: Atedgeofpool Deepend OnleftSwim: Atedgeofpool Deepend OnrightSwim: Atedgeofpool Deepend Onr\
ight DrinkSwim: Atedgeofpool Shallowend FacedownSwim: Atedgeofpool Shallowend FaceupSwim: Atedgeofpool Shallowend Front \
DrinkSwim: Atedgeofpool Shallowend OnleftSwim: Atedgeofpool Shallowend OnrightSwim: Atedgeofpool Shallowend Onright Drin\
kTeeterWalkLean: Bar FrontLean: Bar Front Dance Rock MedLean: Bar Front Drink DrunkLean: Bar Interested LeftLean: Bar On\
backLean: Bar Onback Dance Drink Rock MedLean: Bar Onback DrinkLean: Bar Onback Interested FrontLean: Bar OnleftLean: Ba\
r Onleft DrinkLean: Bar Onleft Drink DrunkLean: Bar OnrightLean: Bar Onright DrinkLean: Bar Onright Drink DrunkLean: Bar\
\x20Onright InterestedLean: Booth Dance TwerkLean: Chainlinkfence FrontLean: CounterLean: Counter OnbackLean: Counter Texti\
ngLean: Post OnleftLean: Post OnrightLean: RailingLean: Railing Dance TwerkLean: Railing FrontLean: Railing Front Cellph\
oneLean: Railing Front Cellphone CameraLean: Railing Front Dance Hiphop MedLean: Railing Front Dance Hiphop Withproprhan\
d LowLean: Railing Front Dance SexyLean: Railing Front Dance Techno MedLean: Railing Front DrinkLean: Railing Front Drin\
k DrunkLean: Railing Front DrunkLean: Railing Front Drunk SmokeLean: Railing Front SmokeLean: Railing Front Vomit DrunkL\
ean: Railing OnbackLean: Railing Onback Dance Drink Rock MedLean: Railing Onback Dance Hiphop Withproprhand LowLean: Rai\
ling Onback Dance Techno LowLean: Railing Onback DrinkLean: Railing Onback SmokeLean: Railing OnleftLean: Railing Onleft\
\x20CellphoneLean: Railing Onleft DrinkLean: Railing Onleft SmokeLean: Railing OnrightLean: Railing Onright CellphoneLean: \
Railing Onright Dance Hiphop MedLean: Railing Onright DrinkLean: Railing Onright SmokeLean: Railing StretchLean: Stage D\
ance TwerkLean: Wall BackLean: Wall Back CellphoneLean: Wall Back ClipboardLean: Wall Back DrinkLean: Wall Back Drink Dr\
unkLean: Wall Back Drink GangvibeLean: Wall Back Eat HandheldfoodLean: Wall Back GangvibeLean: Wall Back InterestedLean:\
\x20Wall Back SmokeLean: Wall Back Smoke CellphoneLean: Wall Back Smoke DrunkLean: Wall Front DrunkLean: Wall OnleftLean: W\
all Onleft CellphoneLean: Wall Onleft DrinkLean: Wall Onleft SmokeLean: Wall OnrightLean: Wall Onright CellphoneLean: Wa\
ll Onright DrinkLean: Wall Onright SmokeLying: Beachchair CellphoneLying: Beachchair DrinkLying: Beachchair Flat Sunbath\
e FacedownLying: Beachchair Flat Sunbathe Facedown CellphoneLying: Beachchair Flat Sunbathe FaceupLying: Beachchair Noar\
mrest CellphoneLying: Beachchair Noarmrest DrinkLying: Beachchair Noarmrest Read BookLying: Beachchair Noarmrest Sunbath\
eLying: Beachchair Read BookLying: Beachchair SunbatheLying: Bench PassedoutLying: Bench SleepLying: Cabanabed Left Cell\
phoneLying: Cabanabed Left DrinkLying: Cabanabed Left OnleftLying: Cabanabed Left OnrightLying: Cabanabed Left ReadLying\
: Cabanabed Left SmokeLying: Cabanabed Right CellphoneLying: Cabanabed Right DrinkLying: Cabanabed Right OnleftLying: Ca\
banabed Right OnrightLying: Cabanabed Right ReadLying: Cabanabed Right SmokeLying: Ground BicyclecrunchesLying: Ground F\
acedown CellphoneLying: Ground Facedown LaptopLying: Ground Facedown Read BookLying: Ground Facedown SleepLying: Ground \
HighLying: Ground HipthrustsLying: Ground HomelessLying: Ground OnbackLying: Ground Onback CellphoneLying: Ground Onback\
\x20ExhaustedLying: Ground Onback ReadLying: Ground OnleftLying: Ground Onleft CellphoneLying: Ground Onleft ReadLying: Gro\
und OnrightLying: Ground Onright CellphoneLying: Ground Onright ReadLying: Ground PassedoutLying: Ground SitupsLying: Gr\
ound Sleep PillowLying: Ground Sunbathe FacedownLying: Ground Sunbathe FaceupLying: PlankLying: Sofa Onback LsideLying: \
Sofa Onback Rside CellphoneLying: Sofa Onleft LsideLying: Sofa Onleft Lside CellphoneLying: Sofa Onright RsideLying: Sof\
a Onright Rside CellphoneLying: Steps PassedoutProp: Atm WithdrawalProp: Atmsmall WithdrawalProp: Bbqgas Cook BurgersPro\
p: Beachshower WashProp: Benchpress LiftProp: CablecrossoversProp: Cashdrawer TellerProp: Cooler GrabdrinkProp: Dipbar D\
ipsProp: Djbooth HiphopProp: Djbooth JohProp: Djbooth LatinProp: Djbooth TechnoProp: Dumpster RummageProp: ExercisebikeP\
rop: Flattopgrill Cook MeatProp: Flattopgrill Cook VeggiesProp: Garbagebin Rummage PlasticcanProp: Generator RepairProp:\
\x20Hostessbooth StandProp: Hottub SitinProp: Hottub Sitin DrinkProp: Hottub Sitin SmokeProp: Hottub SitonProp: Hottub Sito\
n DrinkProp: Hottub Siton SmokeProp: Jackhammer GroundProp: LatpulldownProp: LegpressProp: Lottostand Scratch TicketProp\
: ParkingmeterdigitalProp: PectoralflyProp: PillpressProp: Posiscreen WaitingProp: Pressurewasher WallProp: Pullupbar Pu\
llup 205cmProp: Pullupbar Pullup 240cmProp: Sink Wash HandsProp: Squatrack SquatsProp: TreadmillProp: Vendingmachine Cof\
feeProp: Vendingmachine DrinkProp: Vendingmachine SnackProp: ViewingscopeProp: WatercoolerProp: Workoutbench Flat Dumbbe\
llflyProp: Workoutbench Flat DumbbellpressSit: ArmchairSit: Armchair BoredSit: Armchair DrinkSit: Armchair Eat Handheldf\
ood SandwichSit: Armchair FilenailsSit: Armchair FishingSit: Armchair ReclinerSit: Armchair Recliner DrinkSit: Armchair \
SmokeSit: ArmchairplasticSit: BarstoolSit: Barstool Atbar CellphoneSit: Barstool Atbar DrinkSit: Barstool Atbar Drink Dr\
unkSit: Barstool Atbar Drink FishbowlSit: Barstool Atbar Interested LeftSit: Barstool Atbar Interested Left DrinkSit: Ba\
rstool Atbar Interested RightSit: Barstool Atbar Interested Right DrinkSit: Barstool Atbar PassedoutSit: Barstool Atbar \
SmokeSit: Barstool Atbar WaitingSit: Barstool CellphoneSit: Barstool DrinkSit: Barstool Withback Atbar CellphoneSit: Bar\
stool Withback Atbar DrinkSit: Barstool Withback Atbar Drink DrunkSit: Barstool Withback Atbar Drink FishbowlSit: Barsto\
ol Withback Atbar Eat HandheldfoodSit: Barstool Withback Atbar Interested LeftSit: Barstool Withback Atbar Interested Le\
ft DrinkSit: Barstool Withback Atbar Interested RightSit: Barstool Withback Atbar Interested Right DrinkSit: Barstool Wi\
thback Atbar PassedoutSit: Barstool Withback Atbar SmokeSit: Barstool Withback Atbar WaitingSit: BeachchairSit: Beachcha\
ir ApplysuntanlotionSit: Bed WatchtvSit: BenchSit: Bench AttableSit: Bench Attable CellphoneSit: Bench BoredSit: Bench C\
ellphoneSit: Bench CheckmapSit: Bench Curls LeftarmSit: Bench Curls RightarmSit: Bench DrinkSit: Bench Drink DrunkSit: B\
ench Eat Handheldfood SandwichSit: Bench Feetup LegscrossedSit: Bench Interested LeftSit: Bench Interested RightSit: Ben\
ch LaptopSit: Bench NobackSit: Bench Noback CellphoneSit: Bench Noback DrinkSit: Bench Noback Read BookSit: Bench Onback\
restSit: Bench SmokeSit: BleachersSit: ChairSit: Chair ApplysuntanlotionSit: Chair Atdesk ComputerSit: Chair AttableSit:\
\x20Chair Attable BoredSit: Chair Attable CellphoneSit: Chair Attable Cellphone MakeupSit: Chair Attable CheckmapSit: Chair\
\x20Attable CrosswordSit: Chair Attable DrinkSit: Chair Attable Drink DrunkSit: Chair Attable Drink FishbowlSit: Chair Atta\
ble Drink SmokeSit: Chair Attable Eat HandheldfoodSit: Chair Attable Eat Handheldfood ElongatedSit: Chair Attable Intere\
sted Forward DrinkSit: Chair Attable Interested LeftSit: Chair Attable Interested Left DrinkSit: Chair Attable Intereste\
d RightSit: Chair Attable Interested Right DrinkSit: Chair Attable LaptopSit: Chair Attable PassedoutSit: Chair Attable \
Read BookSit: Chair Attable Read MenuSit: Chair Attable RollsmokeSit: Chair Attable SmokeSit: Chair Attable StressedSit:\
\x20Chair Attable TabletSit: Chair Attable WaitSit: Chair BoredSit: Chair CellphoneSit: Chair Cellphone MakeupSit: Chair Cl\
ean RifleSit: Chair Clipboard FilloutSit: Chair DepressedSit: Chair DrinkSit: Chair Drink Cocktailglass PoshSit: Chair D\
rink Cocktailglass SmokeSit: Chair Drink DrunkSit: Chair Drink Fastfoodcup SmokeSit: Chair Drink GangvibeSit: Chair Drin\
k SmokeSit: Chair Eat HandheldfoodSit: Chair ExhaustedSit: Chair FallasleepSit: Chair FeetonchairSit: Chair GangvibeSit:\
\x20Chair Groom GrossSit: Chair Guard RifleSit: Chair Guard Rifle BoredSit: Chair IllSit: Chair LaptopSit: Chair NobackSit:\
\x20Chair PassedoutSit: Chair Read BookSit: Chair Read MagazineSit: Chair RollcigaretteSit: Chair SlumpedSit: Chair Slumped\
\x20DrinkSit: Chair Slumped SmokeSit: Chair SmokeSit: Chair Smoke BluntSit: Chair StressedSit: Chair TabletSit: Chairmuskok\
aSit: CurbSit: Curb CellphoneSit: Curb CrySit: Curb DrinkSit: Curb Drink GangvibeSit: Curb Eat HandheldfoodSit: Curb Gan\
gvibeSit: Curb PassedoutSit: Curb SmokeSit: GroundSit: Ground ApplysuntanlotionSit: Ground Backonwall BegSit: Ground Bac\
konwall CellphoneSit: Ground Backonwall DepressedSit: Ground Backonwall DrinkSit: Ground Backonwall DrunkSit: Ground Bac\
konwall GenericSit: Ground Backonwall HomelessSit: Ground Backonwall PassedoutSit: Ground Backonwall SmokeSit: Ground Bo\
redSit: Ground CellphoneSit: Ground DepressedSit: Ground DrinkSit: Ground Eat HandheldfoodSit: Ground ExhaustedSit: Grou\
nd HomelessSit: Ground MeditateSit: Ground Ondrugs FlakkaSit: Ground Ondrugs JonesingSit: Ground Ondrugs ParanoidSit: Gr\
ound Ondrugs StonedSit: Ground Read BookSit: Ground SmokeSit: Ground Smoke PipeSit: Ground Suitcase RummageSit: Ground Y\
ogaSit: LedgeSit: Ledge CellphoneSit: Ledge DrinkSit: Ledge Eat HandheldfoodSit: Ledge FeetupSit: Ledge FishingSit: Ledg\
e PoolSit: Ledge SmokeSit: Ledge Smoke DrunkSit: Ledge Vomit DrunkSit: OfficechairSit: Officechair Atdesk CellphoneSit: \
Officechair Atdesk ComputerSit: Officechair Atdesk FeetupSit: Officechair Atdesk LaptopSit: Officechair Atdesk Laptop Sm\
okeSit: Officechair AttableSit: OnpicnictableSit: OntableSit: RailingSit: Sofa Interested LeftSit: Sofa Interested Right\
Sit: Sofa LeftsideSit: Sofa Leftside BoredSit: Sofa Leftside DrinkSit: Sofa Leftside SmokeSit: Sofa MiddleSit: Sofa Midd\
le BoredSit: Sofa Middle DrinkSit: Sofa Middle SmokeSit: Sofa Middle WatchtvSit: Sofa RightsideSit: Sofa Rightside Bored\
Sit: Sofa Rightside DrinkSit: Sofa Rightside FilenailsSit: Sofa Rightside SmokeSit: Sofa Rightside WatchtvSit: StepsSit:\
\x20Steps CellphoneSit: Steps DrinkSit: Steps ReadSit: Steps SmokeSit: Steps Smoke JointDPS: Lean Counter FrontDPS: Lean Ra\
ilingDPS: Lean Railing OnbackDPS: Lean Railing OnleftDPS: Lean Railing OnrightDPS: Lean WallDPS: Lean Wall OnleftDPS: Le\
an Wall OnrightDPS: Sit GroundDPS: Sit Ledge AboveDPS: Sit Ledge BelowDPS: StandDPS: Stand ItemuseLite: Lean Railing Fro\
nt Joh Makeitrain FarLite: Lean Railing Front Joh Makeitrain Near Smoke WeedLite: Lean Railing Onback Joh Makeitrain Nea\
rLite: Lean Railing Onleft Joh Makeitrain NearLite: Lying Ground IntoxicateddrugunresponsiveLite: Sit Bench Intoxicatedd\
rugunresponsiveLite: Sit Chair Leanback Joh Makeitrain NearLite: Sit Chair Leanback Joh Makeitrain Near DrinkLite: Sit C\
hair Leanback Joh Makeitrain Near Smoke WeedLite: Sit Chair Leanforward Joh Makeitrain FarLite: Sit Ground Backonwall In\
toxicateddrugunresponsiveLite: Sit Sofa Leanback Joh Makeitrain NearLite: Sit Sofa Leanback Joh Makeitrain Near DrinkLit\
e: Sit Sofa Leanforward Joh Makeitrain NearLite: Sit Sofa Leanforward Joh Makeitrain Near CellphoneLite: Sit Stage Joh M\
akeitrain NearLite: Stand IntoxicateddrugunresponsiveLite: Stand Joh Makeitrain FarLite: Stand Joh Makeitrain NearLite: \
Stand Joh Makeitrain Near Drink ChampagneLite: Stand Railing Onback Joh Makeitrain Near CellphoneRSP: Sit BenchRSP: Sit \
GroundShared: Crouch FeettogetherShared: Crouch LfootfwdShared: Crouch RfootfwdShared: Kneel BkneedownShared: Lying Grou\
nd Onback ArmsdownShared: Lying Ground Onback ArmsupShared: Lying Ground Onfront ArmsdownShared: Lying Ground Onfront Ar\
msupShared: Sit Chair Attable Feettogether HandsofftableShared: Sit Chair Attable Feettogether HandsontableShared: Sit C\
hair Attable Feettogether Handsontable WproprhShared: Sit Chair FeettogetherShared: Sit Chair Feettogether Moveradjusted\
Shared: Stand Feettogether ArmsneutralStandStand: ApplysuntanlotionStand: ArmscrossedStand: Armscrossed GangvibeStand: A\
rmscrossed Gangvibe SmokeStand: Barbell BicepcurlsStand: Barbell DeadliftStand: Basketball HoldStand: BinocularsStand: B\
rowse ArmscrossedStand: Browse LowshelfStand: Browse MedshelfStand: Browse TableStand: Browse WindowStand: BurpeeStand: \
Camera TakephotoStand: CellphoneStand: Cellphone CameraStand: Cellphone Camera OverheadStand: Cellphone Camera SelfieSta\
nd: Cellphone GangvibeStand: Cellphone PayterminalStand: CheckmapStand: CheerStand: Cheer DrinkStand: Cheer SmokeStand: \
Clean BarStand: Clean CounterStand: Clean Counter SpraybottleStand: Clean GlassStand: Clean TableStand: Clean Table Spra\
ybottleStand: Clean WindowStand: Clipboard InventoryStand: Construction FlaggerStand: Counter Browse GlasscaseStand: Cou\
nter Chop VeggiesStand: Counter ComputerStand: Counter LaptopStand: Counter ShopkeeperStand: Curls BotharmsalternatingSt\
and: Dance Drunk MedStand: Dance Hiphop Cringe MedStand: Dance Hiphop HighStand: Dance Hiphop LowStand: Dance Hiphop Med\
Stand: Dance Hiphop Sexy HighStand: Dance Hiphop Sexy LowStand: Dance Hiphop Sexy MaxStand: Dance Hiphop Sexy MedStand: \
Dance Hiphop SmokeStand: Dance Hiphop Withproprhand LowStand: Dance Hiphop Withproprhand MedStand: Dance Latin Cellphone\
\x20LowStand: Dance Latin Drink LowStand: Dance Latin Drink MedStand: Dance Latin HighStand: Dance Latin LowStand: Dance La\
tin MedStand: Dance Latin Sexy Cellphone HighStand: Dance Latin Sexy Cellphone LowStand: Dance Latin Sexy Drink LowStand\
: Dance Latin Sexy Handsinair HighStand: Dance Latin Sexy HighStand: Dance Latin Sexy LowStand: Dance Rock Drink HighSta\
nd: Dance Rock Drink LowStand: Dance Rock Drink MaxStand: Dance Rock Drink MedStand: Dance Rock HighStand: Dance Rock Lo\
wStand: Dance Rock MaxStand: Dance Rock MedStand: Dance Rock Sexy HighStand: Dance Rock Sexy LowStand: Dance Rock Sexy M\
axStand: Dance Rock Sexy MedStand: Dance Sexy Waiting DancerStand: Dance Techno Cringe HighStand: Dance Techno Cringe Ma\
xStand: Dance Techno Cringe MedStand: Dance Techno Handsinair HighStand: Dance Techno Handsinair LowStand: Dance Techno \
Handsinair MaxStand: Dance Techno Handsinair MedStand: Dance Techno HighStand: Dance Techno LowStand: Dance Techno MaxSt\
and: Dance Techno MedStand: Dance Techno Sexy HighStand: Dance Techno Sexy LowStand: Dance Techno Sexy MaxStand: Dance T\
echno Sexy MedStand: Dance TwerkStand: Drill WallStand: DrinkStand: Drink CellphoneStand: Drink DrunkStand: Drink Gangvi\
beStand: Dumbbell FrontraisesStand: Dumbbell ShrugStand: Eat HandheldfoodStand: ExhaustedStand: FishingStand: FlirtyStan\
d: GenericStand: Generic GangvibeStand: Golf DriverStand: Golf LongironStand: Golf ScorecardStand: Golf ShortironStand: \
Grabberarm Pickup TrashStand: Guard RifleStand: Guard Rifle BoredStand: Guard UnarmedStand: Hammer WallStand: Hedgeclipp\
ersStand: HedgetrimmerStand: Hose DrivewayStand: Hose LawnStand: IllStand: InpoolStand: InspectStand: Inspect Caronlift \
UndercarriageStand: Inwater EdgeofpoolStand: LateralraisesStand: LeafblowerStand: Look Inwindow CreepyStand: Mirror Over\
sinkStand: Mirror Oversink LipstickStand: Mirror SelfieStand: Mirror TallStand: Mop FloorStand: Patrol MilitaryStand: Pe\
eStand: Police GuardStand: ProteinshakeStand: RakeStand: Read MagazineStand: Scan Box WarehouseshelfStand: ShopkeeperSta\
nd: SmokeStand: Smoke Blunt HiphopStand: Smoke DrunkStand: Smoke GangvibeStand: Smoke PipeStand: SquatsStand: StressedSt\
and: StretchStand: Stretch ArmsStand: SurveyconstructionStand: Sweep WithdustpanStand: Sweep WithpushbroomStand: Sweep W\
ithstrawbroomStand: Table BaggingpillsStand: TabletStand: Till SoilStand: TweakStand: WaitStand: Wateringcan PlantersSta\
nd: Weedwacker GroundStand: Weld CounterStand: Workbench Clean CarpartStand: Write NotebookVehicle: Exterior Atv Inspect\
\x20EngineVehicle: Exterior Atv TinkerVehicle: Exterior Car AdmireVehicle: Exterior Car Buff Hood WithragVehicle: Exterior \
Car Buff Roof WithragVehicle: Exterior Car Buff Roof Withrag RightVehicle: Exterior Car Buff Sidepanels WithragVehicle: \
Exterior Car Buff Sidepanels Withrag LeftVehicle: Exterior Car Clean RimsVehicle: Exterior Car Clean Rims Left RearVehic\
le: Exterior Car Clean Rims RightVehicle: Exterior Car Clean Rims Right RearVehicle: Exterior Car Clean Windshield LeftV\
ehicle: Exterior Car Clean Windshield RightVehicle: Exterior Car Lean BackonhoodVehicle: Exterior Car Lean Backonsidepan\
elVehicle: Exterior Car Lean Backonsidepanel LeftVehicle: Exterior Car Lean OverroofVehicle: Exterior Car Lean Overroof \
RightVehicle: Exterior Car Lying OnhoodVehicle: Exterior Car Lying TinkerVehicle: Exterior Car Sit OnhoodVehicle: Exteri\
or Car Sit OntrunkVehicle: Exterior Motorcycle Drink LeftVehicle: Exterior Motorcycle Drink RightVehicle: Exterior Motor\
cycle Tinker LeftVehicle: Exterior Motorcycle Tinker RightVehicle: Exterior Truck Lean TruckbedsidesVehicle: Exterior Tr\
uck Lying OnhoodVehicle: Interact Car InspectengineVehicle: Interact Car Inspectengine WithlightVehicle: Interior Bus Ha\
ndrail Vertical OnleftVehicle: Interior Bus Handrail Vertical OnrightVehicle: Interior Bus SitVehicle: Interior Bus Sit \
Read BookDance: Hip-Hop (High Energy)DANCEDance: Hip-Hop (Medium)Dance: Hip-Hop (Sexy)Dance: Techno (High Energy)Dance: \
Techno (Hands in Air)Dance: Rock (High Energy)Dance: Stage TwerkDJ Booth: Hip-Hop SetDJSITSit: Park BenchSit: Street Cur\
bLounge: Sunbathe Face UpLOUNGESmoke: StandingSMOKESmoke: Blunt (Hip-Hop)Smoke: Lean Against WallSmoke: Roll Cigarette (\
Sit)Drink: StandingDRINKDrink: Drunk SwayDrink: Cocktail Glass (Sit)Lean: Back on WallLEANLean: Left Shoulder on WallLea\
n: Bar Counter FrontLean: Railing OverlookStand: Arms CrossedIDLEStand: Casual WaitPhone: Standing BrowsePHONEPhone: Tak\
e SelfiePhone: Snap PhotoPhone: Texting at CounterTech: Laptop (Seated)TECHCamera: Kneel PhotographCAMERAWorkout: Ground\
\x20PushupsGYMWorkout: Ground SitupsWorkout: Core PlankWorkout: Bicycle CrunchesWorkout: Full StretchWorkout: Barbell Bicep\
\x20CurlsWorkout: Barbell DeadliftCombat: Guard Rifle StanceGUARDCombat: Guard Unarmed StanceCombat: Police GuardCombat: Mi\
litary PatrolGesture: Cheer / CelebrateEMOTERecon: BinocularsRECONRecon: Check Map";

pub static SCENARIOS: [ScenarioRec; 742] = [
    ScenarioRec { hash: 0x779AF551u32, name_off: 0, name_len: 19, cat: 4, _pad: 0 },
    ScenarioRec { hash: 0x44473E5Bu32, name_off: 19, name_len: 30, cat: 4, _pad: 0 },
    ScenarioRec { hash: 0xF8A0E6E6u32, name_off: 49, name_len: 23, cat: 4, _pad: 0 },
    ScenarioRec { hash: 0x3FB293ABu32, name_off: 72, name_len: 26, cat: 4, _pad: 0 },
    ScenarioRec { hash: 0x8CD08ACCu32, name_off: 98, name_len: 27, cat: 4, _pad: 0 },
    ScenarioRec { hash: 0x44A5DABEu32, name_off: 125, name_len: 27, cat: 4, _pad: 0 },
    ScenarioRec { hash: 0xD1BED355u32, name_off: 152, name_len: 29, cat: 4, _pad: 0 },
    ScenarioRec { hash: 0xE72AE9D2u32, name_off: 181, name_len: 40, cat: 4, _pad: 0 },
    ScenarioRec { hash: 0xF7686BFAu32, name_off: 221, name_len: 28, cat: 4, _pad: 0 },
    ScenarioRec { hash: 0x126BDFE0u32, name_off: 249, name_len: 33, cat: 4, _pad: 0 },
    ScenarioRec { hash: 0x1377FD1Du32, name_off: 282, name_len: 33, cat: 4, _pad: 0 },
    ScenarioRec { hash: 0x2E98AB32u32, name_off: 315, name_len: 24, cat: 4, _pad: 0 },
    ScenarioRec { hash: 0xABB711BFu32, name_off: 339, name_len: 31, cat: 4, _pad: 0 },
    ScenarioRec { hash: 0xB2A98BF0u32, name_off: 370, name_len: 28, cat: 4, _pad: 0 },
    ScenarioRec { hash: 0x86CD05A3u32, name_off: 398, name_len: 34, cat: 4, _pad: 0 },
    ScenarioRec { hash: 0xDBF70F7Bu32, name_off: 432, name_len: 23, cat: 4, _pad: 0 },
    ScenarioRec { hash: 0x6089B804u32, name_off: 455, name_len: 17, cat: 4, _pad: 0 },
    ScenarioRec { hash: 0x879D528Cu32, name_off: 472, name_len: 25, cat: 4, _pad: 0 },
    ScenarioRec { hash: 0xE8B27729u32, name_off: 497, name_len: 27, cat: 4, _pad: 0 },
    ScenarioRec { hash: 0x9D481955u32, name_off: 524, name_len: 21, cat: 4, _pad: 0 },
    ScenarioRec { hash: 0x3F91B0A9u32, name_off: 545, name_len: 28, cat: 4, _pad: 0 },
    ScenarioRec { hash: 0x3DC35AE2u32, name_off: 573, name_len: 24, cat: 4, _pad: 0 },
    ScenarioRec { hash: 0x66DE555Eu32, name_off: 597, name_len: 32, cat: 4, _pad: 0 },
    ScenarioRec { hash: 0xAEE380D4u32, name_off: 629, name_len: 28, cat: 4, _pad: 0 },
    ScenarioRec { hash: 0xE039E71Eu32, name_off: 657, name_len: 26, cat: 4, _pad: 0 },
    ScenarioRec { hash: 0x5AA2A51Au32, name_off: 683, name_len: 25, cat: 4, _pad: 0 },
    ScenarioRec { hash: 0x48F3039Fu32, name_off: 708, name_len: 24, cat: 4, _pad: 0 },
    ScenarioRec { hash: 0x3B0545B0u32, name_off: 732, name_len: 20, cat: 4, _pad: 0 },
    ScenarioRec { hash: 0x996D3ECAu32, name_off: 752, name_len: 31, cat: 4, _pad: 0 },
    ScenarioRec { hash: 0xED1D17EBu32, name_off: 783, name_len: 24, cat: 4, _pad: 0 },
    ScenarioRec { hash: 0x99ABDB12u32, name_off: 807, name_len: 27, cat: 4, _pad: 0 },
    ScenarioRec { hash: 0x0AA62A3Bu32, name_off: 834, name_len: 26, cat: 4, _pad: 0 },
    ScenarioRec { hash: 0x08DA83F6u32, name_off: 860, name_len: 28, cat: 4, _pad: 0 },
    ScenarioRec { hash: 0xE984DB42u32, name_off: 888, name_len: 28, cat: 4, _pad: 0 },
    ScenarioRec { hash: 0x05D88161u32, name_off: 916, name_len: 30, cat: 4, _pad: 0 },
    ScenarioRec { hash: 0xD28000E2u32, name_off: 946, name_len: 41, cat: 4, _pad: 0 },
    ScenarioRec { hash: 0x07402B8Au32, name_off: 987, name_len: 29, cat: 4, _pad: 0 },
    ScenarioRec { hash: 0xAAAA74BDu32, name_off: 1016, name_len: 34, cat: 4, _pad: 0 },
    ScenarioRec { hash: 0xD10E8119u32, name_off: 1050, name_len: 34, cat: 4, _pad: 0 },
    ScenarioRec { hash: 0xC0C7CAABu32, name_off: 1084, name_len: 25, cat: 4, _pad: 0 },
    ScenarioRec { hash: 0x57B07A07u32, name_off: 1109, name_len: 32, cat: 4, _pad: 0 },
    ScenarioRec { hash: 0x0A4A59E7u32, name_off: 1141, name_len: 29, cat: 4, _pad: 0 },
    ScenarioRec { hash: 0x37C37477u32, name_off: 1170, name_len: 35, cat: 4, _pad: 0 },
    ScenarioRec { hash: 0xB95AABB6u32, name_off: 1205, name_len: 24, cat: 4, _pad: 0 },
    ScenarioRec { hash: 0xC0014066u32, name_off: 1229, name_len: 18, cat: 4, _pad: 0 },
    ScenarioRec { hash: 0x07F5164Bu32, name_off: 1247, name_len: 26, cat: 4, _pad: 0 },
    ScenarioRec { hash: 0xE9B43937u32, name_off: 1273, name_len: 28, cat: 4, _pad: 0 },
    ScenarioRec { hash: 0x302F756Du32, name_off: 1301, name_len: 22, cat: 4, _pad: 0 },
    ScenarioRec { hash: 0x5A9D66A8u32, name_off: 1323, name_len: 29, cat: 4, _pad: 0 },
    ScenarioRec { hash: 0x283C5598u32, name_off: 1352, name_len: 25, cat: 4, _pad: 0 },
    ScenarioRec { hash: 0x879973EAu32, name_off: 1377, name_len: 33, cat: 4, _pad: 0 },
    ScenarioRec { hash: 0xE2E75C5Du32, name_off: 1410, name_len: 29, cat: 4, _pad: 0 },
    ScenarioRec { hash: 0x182A883Bu32, name_off: 1439, name_len: 27, cat: 4, _pad: 0 },
    ScenarioRec { hash: 0xE1E8D144u32, name_off: 1466, name_len: 26, cat: 4, _pad: 0 },
    ScenarioRec { hash: 0x7D494973u32, name_off: 1492, name_len: 25, cat: 4, _pad: 0 },
    ScenarioRec { hash: 0x3CD974BBu32, name_off: 1517, name_len: 23, cat: 7, _pad: 0 },
    ScenarioRec { hash: 0x2D1507A0u32, name_off: 1540, name_len: 35, cat: 7, _pad: 0 },
    ScenarioRec { hash: 0x70978541u32, name_off: 1575, name_len: 34, cat: 7, _pad: 0 },
    ScenarioRec { hash: 0x77445D4Cu32, name_off: 1609, name_len: 21, cat: 7, _pad: 0 },
    ScenarioRec { hash: 0x7886A39Bu32, name_off: 1630, name_len: 27, cat: 7, _pad: 0 },
    ScenarioRec { hash: 0x0E132F99u32, name_off: 1657, name_len: 18, cat: 7, _pad: 0 },
    ScenarioRec { hash: 0x695765E2u32, name_off: 1675, name_len: 26, cat: 7, _pad: 0 },
    ScenarioRec { hash: 0x83D4BC3Fu32, name_off: 1701, name_len: 27, cat: 7, _pad: 0 },
    ScenarioRec { hash: 0x108261FDu32, name_off: 1728, name_len: 25, cat: 7, _pad: 0 },
    ScenarioRec { hash: 0x584E3908u32, name_off: 1753, name_len: 53, cat: 7, _pad: 0 },
    ScenarioRec { hash: 0x6A1EDA34u32, name_off: 1806, name_len: 52, cat: 7, _pad: 0 },
    ScenarioRec { hash: 0x2B70AE24u32, name_off: 1858, name_len: 27, cat: 7, _pad: 0 },
    ScenarioRec { hash: 0x9FA40385u32, name_off: 1885, name_len: 30, cat: 7, _pad: 0 },
    ScenarioRec { hash: 0xFB48D8B6u32, name_off: 1915, name_len: 25, cat: 7, _pad: 0 },
    ScenarioRec { hash: 0xC06BBBF3u32, name_off: 1940, name_len: 18, cat: 7, _pad: 0 },
    ScenarioRec { hash: 0x7BC83CD5u32, name_off: 1958, name_len: 18, cat: 7, _pad: 0 },
    ScenarioRec { hash: 0x2DE83FA1u32, name_off: 1976, name_len: 21, cat: 8, _pad: 0 },
    ScenarioRec { hash: 0x87748F67u32, name_off: 1997, name_len: 17, cat: 8, _pad: 0 },
    ScenarioRec { hash: 0xA2E24F2Fu32, name_off: 2014, name_len: 22, cat: 8, _pad: 0 },
    ScenarioRec { hash: 0xCA18E074u32, name_off: 2036, name_len: 14, cat: 8, _pad: 0 },
    ScenarioRec { hash: 0x2E979F65u32, name_off: 2050, name_len: 12, cat: 8, _pad: 0 },
    ScenarioRec { hash: 0xD3E53D14u32, name_off: 2062, name_len: 20, cat: 8, _pad: 0 },
    ScenarioRec { hash: 0x0A7E6674u32, name_off: 2082, name_len: 26, cat: 8, _pad: 0 },
    ScenarioRec { hash: 0x173F7AA1u32, name_off: 2108, name_len: 17, cat: 8, _pad: 0 },
    ScenarioRec { hash: 0x37C8450Du32, name_off: 2125, name_len: 21, cat: 8, _pad: 0 },
    ScenarioRec { hash: 0x64FD2914u32, name_off: 2146, name_len: 23, cat: 8, _pad: 0 },
    ScenarioRec { hash: 0xB31AA187u32, name_off: 2169, name_len: 30, cat: 8, _pad: 0 },
    ScenarioRec { hash: 0x27E63611u32, name_off: 2199, name_len: 20, cat: 8, _pad: 0 },
    ScenarioRec { hash: 0x0B61331Au32, name_off: 2219, name_len: 18, cat: 8, _pad: 0 },
    ScenarioRec { hash: 0x1A9338C9u32, name_off: 2237, name_len: 14, cat: 8, _pad: 0 },
    ScenarioRec { hash: 0x0E726ECFu32, name_off: 2251, name_len: 21, cat: 8, _pad: 0 },
    ScenarioRec { hash: 0x90DADCF6u32, name_off: 2272, name_len: 17, cat: 8, _pad: 0 },
    ScenarioRec { hash: 0x3C488CD6u32, name_off: 2289, name_len: 21, cat: 8, _pad: 0 },
    ScenarioRec { hash: 0x548EDBE7u32, name_off: 2310, name_len: 30, cat: 8, _pad: 0 },
    ScenarioRec { hash: 0x658FA5E4u32, name_off: 2340, name_len: 18, cat: 8, _pad: 0 },
    ScenarioRec { hash: 0xDD702D76u32, name_off: 2358, name_len: 11, cat: 8, _pad: 0 },
    ScenarioRec { hash: 0xF4967BF8u32, name_off: 2369, name_len: 18, cat: 8, _pad: 0 },
    ScenarioRec { hash: 0xA3A131C9u32, name_off: 2387, name_len: 16, cat: 8, _pad: 0 },
    ScenarioRec { hash: 0x14EF9BBAu32, name_off: 2403, name_len: 21, cat: 8, _pad: 0 },
    ScenarioRec { hash: 0x42ABB12Bu32, name_off: 2424, name_len: 13, cat: 8, _pad: 0 },
    ScenarioRec { hash: 0x039CAC23u32, name_off: 2437, name_len: 35, cat: 8, _pad: 0 },
    ScenarioRec { hash: 0xBC18F170u32, name_off: 2472, name_len: 33, cat: 8, _pad: 0 },
    ScenarioRec { hash: 0xF5BE5765u32, name_off: 2505, name_len: 38, cat: 8, _pad: 0 },
    ScenarioRec { hash: 0x5F614A1Eu32, name_off: 2543, name_len: 33, cat: 8, _pad: 0 },
    ScenarioRec { hash: 0x0901D91Eu32, name_off: 2576, name_len: 34, cat: 8, _pad: 0 },
    ScenarioRec { hash: 0x93897F29u32, name_off: 2610, name_len: 40, cat: 8, _pad: 0 },
    ScenarioRec { hash: 0x313FCAFCu32, name_off: 2650, name_len: 38, cat: 8, _pad: 0 },
    ScenarioRec { hash: 0x18D830FFu32, name_off: 2688, name_len: 36, cat: 8, _pad: 0 },
    ScenarioRec { hash: 0xB9D603E0u32, name_off: 2724, name_len: 41, cat: 8, _pad: 0 },
    ScenarioRec { hash: 0x309884C6u32, name_off: 2765, name_len: 36, cat: 8, _pad: 0 },
    ScenarioRec { hash: 0x6F2EEAA7u32, name_off: 2801, name_len: 37, cat: 8, _pad: 0 },
    ScenarioRec { hash: 0xFF10543Cu32, name_off: 2838, name_len: 43, cat: 8, _pad: 0 },
    ScenarioRec { hash: 0x8523D583u32, name_off: 2881, name_len: 6, cat: 8, _pad: 0 },
    ScenarioRec { hash: 0x83504C9Cu32, name_off: 2887, name_len: 4, cat: 8, _pad: 0 },
    ScenarioRec { hash: 0x22244739u32, name_off: 2891, name_len: 15, cat: 2, _pad: 0 },
    ScenarioRec { hash: 0x70A9ECD3u32, name_off: 2906, name_len: 30, cat: 2, _pad: 0 },
    ScenarioRec { hash: 0x4AB7AA08u32, name_off: 2936, name_len: 27, cat: 2, _pad: 0 },
    ScenarioRec { hash: 0xCF0BA1EFu32, name_off: 2963, name_len: 25, cat: 2, _pad: 0 },
    ScenarioRec { hash: 0xCC6AFF08u32, name_off: 2988, name_len: 16, cat: 2, _pad: 0 },
    ScenarioRec { hash: 0x3F14E626u32, name_off: 3004, name_len: 37, cat: 2, _pad: 0 },
    ScenarioRec { hash: 0x981E65D0u32, name_off: 3041, name_len: 22, cat: 2, _pad: 0 },
    ScenarioRec { hash: 0x94246746u32, name_off: 3063, name_len: 33, cat: 2, _pad: 0 },
    ScenarioRec { hash: 0x2F3D3F3Fu32, name_off: 3096, name_len: 16, cat: 2, _pad: 0 },
    ScenarioRec { hash: 0x2614F090u32, name_off: 3112, name_len: 22, cat: 2, _pad: 0 },
    ScenarioRec { hash: 0xD9D25EF2u32, name_off: 3134, name_len: 28, cat: 2, _pad: 0 },
    ScenarioRec { hash: 0x81F4EF45u32, name_off: 3162, name_len: 17, cat: 2, _pad: 0 },
    ScenarioRec { hash: 0x95964261u32, name_off: 3179, name_len: 23, cat: 2, _pad: 0 },
    ScenarioRec { hash: 0x4A269468u32, name_off: 3202, name_len: 29, cat: 2, _pad: 0 },
    ScenarioRec { hash: 0x9885F3F1u32, name_off: 3231, name_len: 28, cat: 2, _pad: 0 },
    ScenarioRec { hash: 0x270C0D05u32, name_off: 3259, name_len: 23, cat: 2, _pad: 0 },
    ScenarioRec { hash: 0xED4A0E06u32, name_off: 3282, name_len: 26, cat: 2, _pad: 0 },
    ScenarioRec { hash: 0xE713B2CAu32, name_off: 3308, name_len: 13, cat: 2, _pad: 0 },
    ScenarioRec { hash: 0xD123DC52u32, name_off: 3321, name_len: 20, cat: 2, _pad: 0 },
    ScenarioRec { hash: 0xBCD362C5u32, name_off: 3341, name_len: 21, cat: 2, _pad: 0 },
    ScenarioRec { hash: 0xA6E5EC27u32, name_off: 3362, name_len: 17, cat: 2, _pad: 0 },
    ScenarioRec { hash: 0xF9AB6F11u32, name_off: 3379, name_len: 18, cat: 2, _pad: 0 },
    ScenarioRec { hash: 0x6BBA8379u32, name_off: 3397, name_len: 13, cat: 2, _pad: 0 },
    ScenarioRec { hash: 0xA7E4AEB4u32, name_off: 3410, name_len: 25, cat: 2, _pad: 0 },
    ScenarioRec { hash: 0xE947F606u32, name_off: 3435, name_len: 19, cat: 2, _pad: 0 },
    ScenarioRec { hash: 0xF3343A59u32, name_off: 3454, name_len: 29, cat: 2, _pad: 0 },
    ScenarioRec { hash: 0x7CCD8C4Eu32, name_off: 3483, name_len: 36, cat: 2, _pad: 0 },
    ScenarioRec { hash: 0xDA153B54u32, name_off: 3519, name_len: 36, cat: 2, _pad: 0 },
    ScenarioRec { hash: 0xBFB0C2E9u32, name_off: 3555, name_len: 50, cat: 2, _pad: 0 },
    ScenarioRec { hash: 0x56F2737Au32, name_off: 3605, name_len: 30, cat: 2, _pad: 0 },
    ScenarioRec { hash: 0x45507444u32, name_off: 3635, name_len: 36, cat: 2, _pad: 0 },
    ScenarioRec { hash: 0xA1397A50u32, name_off: 3671, name_len: 25, cat: 2, _pad: 0 },
    ScenarioRec { hash: 0x7AE9D82Eu32, name_off: 3696, name_len: 31, cat: 2, _pad: 0 },
    ScenarioRec { hash: 0x4934FB32u32, name_off: 3727, name_len: 25, cat: 2, _pad: 0 },
    ScenarioRec { hash: 0x45080F76u32, name_off: 3752, name_len: 31, cat: 2, _pad: 0 },
    ScenarioRec { hash: 0x2DBAD9FCu32, name_off: 3783, name_len: 25, cat: 2, _pad: 0 },
    ScenarioRec { hash: 0x6DFADDF9u32, name_off: 3808, name_len: 31, cat: 2, _pad: 0 },
    ScenarioRec { hash: 0xDA9A5D5Du32, name_off: 3839, name_len: 20, cat: 2, _pad: 0 },
    ScenarioRec { hash: 0xBC0AF755u32, name_off: 3859, name_len: 41, cat: 2, _pad: 0 },
    ScenarioRec { hash: 0x35DDC03Eu32, name_off: 3900, name_len: 51, cat: 2, _pad: 0 },
    ScenarioRec { hash: 0xF473D08Cu32, name_off: 3951, name_len: 37, cat: 2, _pad: 0 },
    ScenarioRec { hash: 0xC18DCFB7u32, name_off: 3988, name_len: 26, cat: 2, _pad: 0 },
    ScenarioRec { hash: 0x215F6001u32, name_off: 4014, name_len: 26, cat: 2, _pad: 0 },
    ScenarioRec { hash: 0x9543A08Eu32, name_off: 4040, name_len: 20, cat: 2, _pad: 0 },
    ScenarioRec { hash: 0x84C72295u32, name_off: 4060, name_len: 30, cat: 2, _pad: 0 },
    ScenarioRec { hash: 0xA27F81B8u32, name_off: 4090, name_len: 26, cat: 2, _pad: 0 },
    ScenarioRec { hash: 0x8AA25F61u32, name_off: 4116, name_len: 26, cat: 2, _pad: 0 },
    ScenarioRec { hash: 0xA45F2C99u32, name_off: 4142, name_len: 21, cat: 2, _pad: 0 },
    ScenarioRec { hash: 0x5E34CE62u32, name_off: 4163, name_len: 31, cat: 2, _pad: 0 },
    ScenarioRec { hash: 0x6763FB8Au32, name_off: 4194, name_len: 38, cat: 2, _pad: 0 },
    ScenarioRec { hash: 0x128F2064u32, name_off: 4232, name_len: 27, cat: 2, _pad: 0 },
    ScenarioRec { hash: 0x205E9E41u32, name_off: 4259, name_len: 27, cat: 2, _pad: 0 },
    ScenarioRec { hash: 0xB16F0A09u32, name_off: 4286, name_len: 21, cat: 2, _pad: 0 },
    ScenarioRec { hash: 0xBEB35F78u32, name_off: 4307, name_len: 23, cat: 2, _pad: 0 },
    ScenarioRec { hash: 0xC5B2C76Au32, name_off: 4330, name_len: 15, cat: 2, _pad: 0 },
    ScenarioRec { hash: 0x289A69E5u32, name_off: 4345, name_len: 25, cat: 2, _pad: 0 },
    ScenarioRec { hash: 0xD59F2AF0u32, name_off: 4370, name_len: 25, cat: 2, _pad: 0 },
    ScenarioRec { hash: 0xBB02456Cu32, name_off: 4395, name_len: 21, cat: 2, _pad: 0 },
    ScenarioRec { hash: 0x16628BD9u32, name_off: 4416, name_len: 27, cat: 2, _pad: 0 },
    ScenarioRec { hash: 0x095F69FCu32, name_off: 4443, name_len: 30, cat: 2, _pad: 0 },
    ScenarioRec { hash: 0xA0BAD646u32, name_off: 4473, name_len: 32, cat: 2, _pad: 0 },
    ScenarioRec { hash: 0xE1D399ADu32, name_off: 4505, name_len: 24, cat: 2, _pad: 0 },
    ScenarioRec { hash: 0xBCCE7A16u32, name_off: 4529, name_len: 26, cat: 2, _pad: 0 },
    ScenarioRec { hash: 0x4226A092u32, name_off: 4555, name_len: 21, cat: 2, _pad: 0 },
    ScenarioRec { hash: 0xB0941CD8u32, name_off: 4576, name_len: 31, cat: 2, _pad: 0 },
    ScenarioRec { hash: 0x6981CBB9u32, name_off: 4607, name_len: 27, cat: 2, _pad: 0 },
    ScenarioRec { hash: 0x47C8A52Bu32, name_off: 4634, name_len: 22, cat: 2, _pad: 0 },
    ScenarioRec { hash: 0x8B90CC21u32, name_off: 4656, name_len: 17, cat: 2, _pad: 0 },
    ScenarioRec { hash: 0x7187F3F7u32, name_off: 4673, name_len: 27, cat: 2, _pad: 0 },
    ScenarioRec { hash: 0x1DC1B33Du32, name_off: 4700, name_len: 23, cat: 2, _pad: 0 },
    ScenarioRec { hash: 0xE7ECB39Au32, name_off: 4723, name_len: 23, cat: 2, _pad: 0 },
    ScenarioRec { hash: 0xCFCF7AA5u32, name_off: 4746, name_len: 18, cat: 2, _pad: 0 },
    ScenarioRec { hash: 0x48E3E85Cu32, name_off: 4764, name_len: 28, cat: 2, _pad: 0 },
    ScenarioRec { hash: 0x23D33338u32, name_off: 4792, name_len: 24, cat: 2, _pad: 0 },
    ScenarioRec { hash: 0xC5B83646u32, name_off: 4816, name_len: 24, cat: 2, _pad: 0 },
    ScenarioRec { hash: 0x04616FAEu32, name_off: 4840, name_len: 27, cat: 3, _pad: 0 },
    ScenarioRec { hash: 0xC978FDE6u32, name_off: 4867, name_len: 23, cat: 3, _pad: 0 },
    ScenarioRec { hash: 0x256E182Au32, name_off: 4890, name_len: 40, cat: 3, _pad: 0 },
    ScenarioRec { hash: 0xE3178AB0u32, name_off: 4930, name_len: 50, cat: 3, _pad: 0 },
    ScenarioRec { hash: 0xAED6A34Cu32, name_off: 4980, name_len: 38, cat: 3, _pad: 0 },
    ScenarioRec { hash: 0x426E2C80u32, name_off: 5018, name_len: 37, cat: 3, _pad: 0 },
    ScenarioRec { hash: 0xDE4D42B1u32, name_off: 5055, name_len: 33, cat: 3, _pad: 0 },
    ScenarioRec { hash: 0xC82A72EEu32, name_off: 5088, name_len: 37, cat: 3, _pad: 0 },
    ScenarioRec { hash: 0x8444291Cu32, name_off: 5125, name_len: 36, cat: 3, _pad: 0 },
    ScenarioRec { hash: 0x162319ADu32, name_off: 5161, name_len: 27, cat: 3, _pad: 0 },
    ScenarioRec { hash: 0x18171368u32, name_off: 5188, name_len: 26, cat: 3, _pad: 0 },
    ScenarioRec { hash: 0x558C9C86u32, name_off: 5214, name_len: 22, cat: 3, _pad: 0 },
    ScenarioRec { hash: 0x382DEFF5u32, name_off: 5236, name_len: 18, cat: 3, _pad: 0 },
    ScenarioRec { hash: 0x80DCFA90u32, name_off: 5254, name_len: 31, cat: 3, _pad: 0 },
    ScenarioRec { hash: 0x83D89310u32, name_off: 5285, name_len: 27, cat: 3, _pad: 0 },
    ScenarioRec { hash: 0x02798CD9u32, name_off: 5312, name_len: 28, cat: 3, _pad: 0 },
    ScenarioRec { hash: 0x0EC4A567u32, name_off: 5340, name_len: 29, cat: 3, _pad: 0 },
    ScenarioRec { hash: 0xCDB3E362u32, name_off: 5369, name_len: 26, cat: 3, _pad: 0 },
    ScenarioRec { hash: 0xA8FEBF47u32, name_off: 5395, name_len: 27, cat: 3, _pad: 0 },
    ScenarioRec { hash: 0x8C1CE2F3u32, name_off: 5422, name_len: 32, cat: 3, _pad: 0 },
    ScenarioRec { hash: 0x389F73DEu32, name_off: 5454, name_len: 28, cat: 3, _pad: 0 },
    ScenarioRec { hash: 0x77B22742u32, name_off: 5482, name_len: 29, cat: 3, _pad: 0 },
    ScenarioRec { hash: 0xF2B9D1CFu32, name_off: 5511, name_len: 30, cat: 3, _pad: 0 },
    ScenarioRec { hash: 0xFEBC1160u32, name_off: 5541, name_len: 27, cat: 3, _pad: 0 },
    ScenarioRec { hash: 0x46A5C780u32, name_off: 5568, name_len: 28, cat: 3, _pad: 0 },
    ScenarioRec { hash: 0xCA0D442Au32, name_off: 5596, name_len: 29, cat: 3, _pad: 0 },
    ScenarioRec { hash: 0x6F76B60Fu32, name_off: 5625, name_len: 32, cat: 3, _pad: 0 },
    ScenarioRec { hash: 0x4F17FABCu32, name_off: 5657, name_len: 29, cat: 3, _pad: 0 },
    ScenarioRec { hash: 0x34F47057u32, name_off: 5686, name_len: 32, cat: 3, _pad: 0 },
    ScenarioRec { hash: 0xCCB80502u32, name_off: 5718, name_len: 28, cat: 3, _pad: 0 },
    ScenarioRec { hash: 0xC324C6C5u32, name_off: 5746, name_len: 18, cat: 3, _pad: 0 },
    ScenarioRec { hash: 0x3E3AA593u32, name_off: 5764, name_len: 24, cat: 3, _pad: 0 },
    ScenarioRec { hash: 0xF359A823u32, name_off: 5788, name_len: 22, cat: 3, _pad: 0 },
    ScenarioRec { hash: 0xC244946Du32, name_off: 5810, name_len: 20, cat: 3, _pad: 0 },
    ScenarioRec { hash: 0x9074D356u32, name_off: 5830, name_len: 30, cat: 3, _pad: 0 },
    ScenarioRec { hash: 0xF96C7EA6u32, name_off: 5860, name_len: 30, cat: 3, _pad: 0 },
    ScenarioRec { hash: 0x35BCF519u32, name_off: 5890, name_len: 25, cat: 3, _pad: 0 },
    ScenarioRec { hash: 0x6F797360u32, name_off: 5915, name_len: 20, cat: 3, _pad: 0 },
    ScenarioRec { hash: 0x2693B4B1u32, name_off: 5935, name_len: 30, cat: 3, _pad: 0 },
    ScenarioRec { hash: 0x7D0FFA51u32, name_off: 5965, name_len: 25, cat: 3, _pad: 0 },
    ScenarioRec { hash: 0x26BCB2F2u32, name_off: 5990, name_len: 21, cat: 3, _pad: 0 },
    ScenarioRec { hash: 0xC246109Du32, name_off: 6011, name_len: 31, cat: 3, _pad: 0 },
    ScenarioRec { hash: 0xFF0745A0u32, name_off: 6042, name_len: 26, cat: 3, _pad: 0 },
    ScenarioRec { hash: 0x25ABA0AFu32, name_off: 6068, name_len: 23, cat: 3, _pad: 0 },
    ScenarioRec { hash: 0x30CF8238u32, name_off: 6091, name_len: 20, cat: 3, _pad: 0 },
    ScenarioRec { hash: 0xCFA764BCu32, name_off: 6111, name_len: 26, cat: 3, _pad: 0 },
    ScenarioRec { hash: 0xE2BCA31Du32, name_off: 6137, name_len: 31, cat: 3, _pad: 0 },
    ScenarioRec { hash: 0xB8843E57u32, name_off: 6168, name_len: 29, cat: 3, _pad: 0 },
    ScenarioRec { hash: 0x79245B1Cu32, name_off: 6197, name_len: 12, cat: 3, _pad: 0 },
    ScenarioRec { hash: 0xA5EF17D5u32, name_off: 6209, name_len: 24, cat: 3, _pad: 0 },
    ScenarioRec { hash: 0x69D31728u32, name_off: 6233, name_len: 34, cat: 3, _pad: 0 },
    ScenarioRec { hash: 0x5D1CA272u32, name_off: 6267, name_len: 24, cat: 3, _pad: 0 },
    ScenarioRec { hash: 0xB83C2322u32, name_off: 6291, name_len: 34, cat: 3, _pad: 0 },
    ScenarioRec { hash: 0x6543649Eu32, name_off: 6325, name_len: 25, cat: 3, _pad: 0 },
    ScenarioRec { hash: 0x32E07066u32, name_off: 6350, name_len: 35, cat: 3, _pad: 0 },
    ScenarioRec { hash: 0xB289B656u32, name_off: 6385, name_len: 22, cat: 3, _pad: 0 },
    ScenarioRec { hash: 0x873C02E9u32, name_off: 6407, name_len: 20, cat: 5, _pad: 0 },
    ScenarioRec { hash: 0xDC7C75EEu32, name_off: 6427, name_len: 25, cat: 5, _pad: 0 },
    ScenarioRec { hash: 0xAC030B3Eu32, name_off: 6452, name_len: 25, cat: 5, _pad: 0 },
    ScenarioRec { hash: 0x5B1C6AD5u32, name_off: 6477, name_len: 22, cat: 5, _pad: 0 },
    ScenarioRec { hash: 0x5536868Du32, name_off: 6499, name_len: 21, cat: 5, _pad: 0 },
    ScenarioRec { hash: 0x16B31DDDu32, name_off: 6520, name_len: 21, cat: 5, _pad: 0 },
    ScenarioRec { hash: 0xE971607Cu32, name_off: 6541, name_len: 23, cat: 5, _pad: 0 },
    ScenarioRec { hash: 0x58AE4CCBu32, name_off: 6564, name_len: 22, cat: 5, _pad: 0 },
    ScenarioRec { hash: 0xF3D744ADu32, name_off: 6586, name_len: 17, cat: 5, _pad: 0 },
    ScenarioRec { hash: 0xF0B1025Bu32, name_off: 6603, name_len: 20, cat: 5, _pad: 0 },
    ScenarioRec { hash: 0xF0A986D7u32, name_off: 6623, name_len: 17, cat: 5, _pad: 0 },
    ScenarioRec { hash: 0x31903812u32, name_off: 6640, name_len: 19, cat: 5, _pad: 0 },
    ScenarioRec { hash: 0xBDE18160u32, name_off: 6659, name_len: 20, cat: 5, _pad: 0 },
    ScenarioRec { hash: 0x294C8FC5u32, name_off: 6679, name_len: 22, cat: 5, _pad: 0 },
    ScenarioRec { hash: 0xE8E1BA72u32, name_off: 6701, name_len: 18, cat: 5, _pad: 0 },
    ScenarioRec { hash: 0x53DFBB0Eu32, name_off: 6719, name_len: 28, cat: 5, _pad: 0 },
    ScenarioRec { hash: 0x871DAEFCu32, name_off: 6747, name_len: 31, cat: 5, _pad: 0 },
    ScenarioRec { hash: 0x0FF645FDu32, name_off: 6778, name_len: 35, cat: 5, _pad: 0 },
    ScenarioRec { hash: 0x821E9167u32, name_off: 6813, name_len: 22, cat: 5, _pad: 0 },
    ScenarioRec { hash: 0x07F7CEEBu32, name_off: 6835, name_len: 24, cat: 5, _pad: 0 },
    ScenarioRec { hash: 0x8937B731u32, name_off: 6859, name_len: 18, cat: 5, _pad: 0 },
    ScenarioRec { hash: 0x3125C7C2u32, name_off: 6877, name_len: 24, cat: 5, _pad: 0 },
    ScenarioRec { hash: 0x7416A5A3u32, name_off: 6901, name_len: 24, cat: 5, _pad: 0 },
    ScenarioRec { hash: 0xCE55054Bu32, name_off: 6925, name_len: 18, cat: 5, _pad: 0 },
    ScenarioRec { hash: 0x5BB582A5u32, name_off: 6943, name_len: 24, cat: 5, _pad: 0 },
    ScenarioRec { hash: 0x850ABD1Fu32, name_off: 6967, name_len: 24, cat: 5, _pad: 0 },
    ScenarioRec { hash: 0x74ED5907u32, name_off: 6991, name_len: 23, cat: 5, _pad: 0 },
    ScenarioRec { hash: 0x50185161u32, name_off: 7014, name_len: 17, cat: 5, _pad: 0 },
    ScenarioRec { hash: 0x5D9AAF26u32, name_off: 7031, name_len: 14, cat: 5, _pad: 0 },
    ScenarioRec { hash: 0x78E223E5u32, name_off: 7045, name_len: 31, cat: 5, _pad: 0 },
    ScenarioRec { hash: 0xDBD1D6A9u32, name_off: 7076, name_len: 25, cat: 5, _pad: 0 },
    ScenarioRec { hash: 0xEE1E4403u32, name_off: 7101, name_len: 17, cat: 5, _pad: 0 },
    ScenarioRec { hash: 0x465AE312u32, name_off: 7118, name_len: 15, cat: 5, _pad: 0 },
    ScenarioRec { hash: 0x87A6D911u32, name_off: 7133, name_len: 24, cat: 5, _pad: 0 },
    ScenarioRec { hash: 0x7C1DEFF5u32, name_off: 7157, name_len: 25, cat: 5, _pad: 0 },
    ScenarioRec { hash: 0x924F0761u32, name_off: 7182, name_len: 28, cat: 5, _pad: 0 },
    ScenarioRec { hash: 0x8EC5546Eu32, name_off: 7210, name_len: 28, cat: 5, _pad: 0 },
    ScenarioRec { hash: 0xF9EAE62Cu32, name_off: 7238, name_len: 21, cat: 5, _pad: 0 },
    ScenarioRec { hash: 0xAAD69EFEu32, name_off: 7259, name_len: 22, cat: 5, _pad: 0 },
    ScenarioRec { hash: 0x77B9218Du32, name_off: 7281, name_len: 15, cat: 5, _pad: 0 },
    ScenarioRec { hash: 0x03440D83u32, name_off: 7296, name_len: 27, cat: 5, _pad: 0 },
    ScenarioRec { hash: 0x3D027FC2u32, name_off: 7323, name_len: 26, cat: 5, _pad: 0 },
    ScenarioRec { hash: 0x508AB9DCu32, name_off: 7349, name_len: 26, cat: 5, _pad: 0 },
    ScenarioRec { hash: 0x0B53F0A1u32, name_off: 7375, name_len: 18, cat: 5, _pad: 0 },
    ScenarioRec { hash: 0xD3C2F298u32, name_off: 7393, name_len: 17, cat: 5, _pad: 0 },
    ScenarioRec { hash: 0x39A613ECu32, name_off: 7410, name_len: 35, cat: 5, _pad: 0 },
    ScenarioRec { hash: 0x895F59EFu32, name_off: 7445, name_len: 37, cat: 5, _pad: 0 },
    ScenarioRec { hash: 0x1EDC8D07u32, name_off: 7482, name_len: 13, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0x1E0970E9u32, name_off: 7495, name_len: 19, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0x00F53088u32, name_off: 7514, name_len: 19, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0x3ECE1504u32, name_off: 7533, name_len: 39, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0x18931BA5u32, name_off: 7572, name_len: 23, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0x48B57901u32, name_off: 7595, name_len: 21, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0x3F7716ADu32, name_off: 7616, name_len: 22, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0xDE9F573Bu32, name_off: 7638, name_len: 28, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0xF7E1DF3Bu32, name_off: 7666, name_len: 19, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0x84BD61F5u32, name_off: 7685, name_len: 20, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0x1A751DE6u32, name_off: 7705, name_len: 13, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0x900DBE8Eu32, name_off: 7718, name_len: 29, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0x016476CCu32, name_off: 7747, name_len: 25, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0x92D987A4u32, name_off: 7772, name_len: 31, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0xE2E43BC4u32, name_off: 7803, name_len: 34, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0x4A729802u32, name_off: 7837, name_len: 35, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0xAE384ECDu32, name_off: 7872, name_len: 41, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0x7140C83Au32, name_off: 7913, name_len: 36, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0x65287E0Au32, name_off: 7949, name_len: 42, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0x0B423CE7u32, name_off: 7991, name_len: 29, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0x57C84545u32, name_off: 8020, name_len: 25, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0xE82C6C29u32, name_off: 8045, name_len: 27, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0xA1E6D488u32, name_off: 8072, name_len: 23, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0xBEA3A7FBu32, name_off: 8095, name_len: 19, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0x1CDC344Cu32, name_off: 8114, name_len: 38, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0x757E6B1Du32, name_off: 8152, name_len: 34, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0xA145FEF1u32, name_off: 8186, name_len: 40, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0x1BEEFE3Cu32, name_off: 8226, name_len: 43, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0x81D23972u32, name_off: 8269, name_len: 45, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0xC66DB5BBu32, name_off: 8314, name_len: 44, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0x70BFC1BBu32, name_off: 8358, name_len: 50, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0x3A9258BFu32, name_off: 8408, name_len: 45, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0x924E8263u32, name_off: 8453, name_len: 51, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0xF339E9D1u32, name_off: 8504, name_len: 38, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0x89271C8Du32, name_off: 8542, name_len: 34, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0xEB212A8Au32, name_off: 8576, name_len: 36, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0x3A7AD3F6u32, name_off: 8612, name_len: 15, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0xC7225C81u32, name_off: 8627, name_len: 33, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0x5932996Bu32, name_off: 8660, name_len: 16, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0x4867E9C3u32, name_off: 8676, name_len: 10, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0xA6268CB2u32, name_off: 8686, name_len: 18, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0xA9947E59u32, name_off: 8704, name_len: 28, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0xF8E3AE4Cu32, name_off: 8732, name_len: 16, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0xB8C21A33u32, name_off: 8748, name_len: 20, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0x6E0D3E3Du32, name_off: 8768, name_len: 19, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0xAE721438u32, name_off: 8787, name_len: 24, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0xCE5D1B62u32, name_off: 8811, name_len: 25, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0x9C97D974u32, name_off: 8836, name_len: 16, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0x974D2A56u32, name_off: 8852, name_len: 22, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0xA57A1677u32, name_off: 8874, name_len: 36, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0x051AB0CFu32, name_off: 8910, name_len: 29, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0x328D429Du32, name_off: 8939, name_len: 26, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0x2149B141u32, name_off: 8965, name_len: 27, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0x77B8BC60u32, name_off: 8992, name_len: 17, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0x7CFBB958u32, name_off: 9009, name_len: 17, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0xFA6446E1u32, name_off: 9026, name_len: 27, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0xBE8F8536u32, name_off: 9053, name_len: 23, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0x0A143E92u32, name_off: 9076, name_len: 27, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0x9A6ED19Fu32, name_off: 9103, name_len: 21, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0xEF21B7EDu32, name_off: 9124, name_len: 16, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0x59BAD196u32, name_off: 9140, name_len: 14, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0xCE2530B4u32, name_off: 9154, name_len: 10, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0x91322A9Fu32, name_off: 9164, name_len: 28, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0xEA94426Fu32, name_off: 9192, name_len: 26, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0x3E5C6B0Du32, name_off: 9218, name_len: 18, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0x168CA99Eu32, name_off: 9236, name_len: 24, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0x15EA3162u32, name_off: 9260, name_len: 28, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0xEF965A76u32, name_off: 9288, name_len: 35, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0xB9E863BAu32, name_off: 9323, name_len: 27, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0xCBA221F0u32, name_off: 9350, name_len: 28, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0x1D47D2B5u32, name_off: 9378, name_len: 24, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0x81495A48u32, name_off: 9402, name_len: 30, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0xAEAA827Bu32, name_off: 9432, name_len: 33, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0x7ABC10C3u32, name_off: 9465, name_len: 30, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0x1FE6514Du32, name_off: 9495, name_len: 35, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0x90012D10u32, name_off: 9530, name_len: 45, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0x60CA0367u32, name_off: 9575, name_len: 43, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0xE7B42FE6u32, name_off: 9618, name_len: 34, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0x81769ACAu32, name_off: 9652, name_len: 40, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0x8EBFF16Bu32, name_off: 9692, name_len: 35, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0xCAB26CE5u32, name_off: 9727, name_len: 41, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0x18E41A64u32, name_off: 9768, name_len: 25, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0x282AAFB0u32, name_off: 9793, name_len: 28, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0xC4FC24F9u32, name_off: 9821, name_len: 28, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0xD86B0139u32, name_off: 9849, name_len: 28, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0x8E11908Eu32, name_off: 9877, name_len: 28, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0xCA681FE7u32, name_off: 9905, name_len: 24, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0x136EB74Du32, name_off: 9929, name_len: 27, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0x277906BCu32, name_off: 9956, name_len: 25, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0xA8D07DD7u32, name_off: 9981, name_len: 23, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0x037D369Fu32, name_off: 10004, name_len: 16, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0x96AD9101u32, name_off: 10020, name_len: 20, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0x089A2D90u32, name_off: 10040, name_len: 27, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0x34A2ABE4u32, name_off: 10067, name_len: 22, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0xA5644C72u32, name_off: 10089, name_len: 28, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0xD2CB9D8Au32, name_off: 10117, name_len: 20, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0x3780F770u32, name_off: 10137, name_len: 16, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0x5CA8AF8Cu32, name_off: 10153, name_len: 35, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0x7EE32C55u32, name_off: 10188, name_len: 36, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0xAA9A1B77u32, name_off: 10224, name_len: 22, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0xD7D3912Du32, name_off: 10246, name_len: 34, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0x66C55B51u32, name_off: 10280, name_len: 25, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0x293DB535u32, name_off: 10305, name_len: 22, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0x42621340u32, name_off: 10327, name_len: 27, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0x7DBC70E5u32, name_off: 10354, name_len: 20, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0x6826476Fu32, name_off: 10374, name_len: 21, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0xD1DFDD12u32, name_off: 10395, name_len: 22, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0x39BD2F54u32, name_off: 10417, name_len: 19, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0x0F1D26A4u32, name_off: 10436, name_len: 22, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0x7D0BA167u32, name_off: 10458, name_len: 22, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0xE514302Fu32, name_off: 10480, name_len: 28, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0xCF24DD08u32, name_off: 10508, name_len: 14, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0xCA2CBE6Eu32, name_off: 10522, name_len: 17, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0x27CE4DE8u32, name_off: 10539, name_len: 17, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0x85971DBFu32, name_off: 10556, name_len: 20, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0x0F8B1DBBu32, name_off: 10576, name_len: 20, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0xF235D2D9u32, name_off: 10596, name_len: 24, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0xAF47382Du32, name_off: 10620, name_len: 24, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0xBC8ECB21u32, name_off: 10644, name_len: 18, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0xFB2EBD32u32, name_off: 10662, name_len: 24, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0x48C37295u32, name_off: 10686, name_len: 24, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0x53646925u32, name_off: 10710, name_len: 16, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0xAB48B0A6u32, name_off: 10726, name_len: 22, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0x74D507F6u32, name_off: 10748, name_len: 19, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0x3CA30931u32, name_off: 10767, name_len: 17, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0x669B3160u32, name_off: 10784, name_len: 17, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0x780C425Au32, name_off: 10801, name_len: 9, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0xA2141127u32, name_off: 10810, name_len: 19, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0x88755249u32, name_off: 10829, name_len: 13, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0x43D7AD1Cu32, name_off: 10842, name_len: 15, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0xD466E540u32, name_off: 10857, name_len: 24, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0xA0D0E293u32, name_off: 10881, name_len: 26, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0x041CC95Bu32, name_off: 10907, name_len: 18, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0xE5DE56E2u32, name_off: 10925, name_len: 19, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0xD7D5DC84u32, name_off: 10944, name_len: 15, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0x74A70E3Au32, name_off: 10959, name_len: 11, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0x05E7379Fu32, name_off: 10970, name_len: 29, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0x007211B5u32, name_off: 10999, name_len: 26, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0x302E67D2u32, name_off: 11025, name_len: 32, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0xC9EC1B0Fu32, name_off: 11057, name_len: 32, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0x76E04655u32, name_off: 11089, name_len: 28, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0x821D9E72u32, name_off: 11117, name_len: 28, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0xFF57ED99u32, name_off: 11145, name_len: 30, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0xC73ECEADu32, name_off: 11175, name_len: 31, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0x6E779613u32, name_off: 11206, name_len: 32, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0xB5C3659Eu32, name_off: 11238, name_len: 28, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0x1C9DE9F9u32, name_off: 11266, name_len: 17, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0x0567F8BFu32, name_off: 11283, name_len: 21, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0xA7F95286u32, name_off: 11304, name_len: 21, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0xCC094284u32, name_off: 11325, name_len: 17, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0xADC6AB66u32, name_off: 11342, name_len: 28, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0xF27A5834u32, name_off: 11370, name_len: 21, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0x44211B1Eu32, name_off: 11391, name_len: 20, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0x49A7A885u32, name_off: 11411, name_len: 20, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0x7FEE33B4u32, name_off: 11431, name_len: 26, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0xE0752EC6u32, name_off: 11457, name_len: 28, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0x75FE6929u32, name_off: 11485, name_len: 28, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0x9DF29BB7u32, name_off: 11513, name_len: 26, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0x407C522Cu32, name_off: 11539, name_len: 21, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0x5ECF315Du32, name_off: 11560, name_len: 17, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0x00D32D0Cu32, name_off: 11577, name_len: 22, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0xF8C95634u32, name_off: 11599, name_len: 28, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0xEF7C9ECAu32, name_off: 11627, name_len: 16, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0x8236B885u32, name_off: 11643, name_len: 10, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0xB3E7E372u32, name_off: 11653, name_len: 20, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0x9E348C3Bu32, name_off: 11673, name_len: 16, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0xCE33FB04u32, name_off: 11689, name_len: 27, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0xA581424Fu32, name_off: 11716, name_len: 17, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0x34F5D032u32, name_off: 11733, name_len: 18, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0x02C308D1u32, name_off: 11751, name_len: 15, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0x35CACE9Eu32, name_off: 11766, name_len: 16, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0x707B59ADu32, name_off: 11782, name_len: 22, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0xA05F35C3u32, name_off: 11804, name_len: 22, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0xBC6C3E39u32, name_off: 11826, name_len: 16, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0x51CF9A20u32, name_off: 11842, name_len: 33, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0xEA729A0Cu32, name_off: 11875, name_len: 32, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0xC18B708Bu32, name_off: 11907, name_len: 30, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0x05F5805Cu32, name_off: 11937, name_len: 30, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0x579259D7u32, name_off: 11967, name_len: 36, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0xCEDDB381u32, name_off: 12003, name_len: 24, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0xE6D08502u32, name_off: 12027, name_len: 18, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0xF1DC3DEBu32, name_off: 12045, name_len: 12, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0x3F524D8Eu32, name_off: 12057, name_len: 12, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0x77D283F2u32, name_off: 12069, name_len: 25, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0xF4DD2DA1u32, name_off: 12094, name_len: 26, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0x6E4D81EEu32, name_off: 12120, name_len: 18, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0x29CA37CCu32, name_off: 12138, name_len: 24, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0x7AAB3F3Au32, name_off: 12162, name_len: 24, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0x7F189239u32, name_off: 12186, name_len: 24, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0xDCB81ADDu32, name_off: 12210, name_len: 16, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0x966C6544u32, name_off: 12226, name_len: 22, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0x7E3A8C0Fu32, name_off: 12248, name_len: 22, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0xBB15628Bu32, name_off: 12270, name_len: 22, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0xA16BAC02u32, name_off: 12292, name_len: 24, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0xE401DEB2u32, name_off: 12316, name_len: 19, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0x3934354Au32, name_off: 12335, name_len: 25, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0x6B7E5292u32, name_off: 12360, name_len: 25, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0xEE7ED183u32, name_off: 12385, name_len: 29, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0x8A3FD5BCu32, name_off: 12414, name_len: 25, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0x2ED39A75u32, name_off: 12439, name_len: 27, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0xC0364B35u32, name_off: 12466, name_len: 10, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0x878CF877u32, name_off: 12476, name_len: 20, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0x73596214u32, name_off: 12496, name_len: 16, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0xDEFE3FE2u32, name_off: 12512, name_len: 15, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0xAB1DF317u32, name_off: 12527, name_len: 16, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0xCF6A3946u32, name_off: 12543, name_len: 22, cat: 0, _pad: 0 },
    ScenarioRec { hash: 0xA36A0FA0u32, name_off: 12565, name_len: 23, cat: 9, _pad: 0 },
    ScenarioRec { hash: 0x978F91CCu32, name_off: 12588, name_len: 17, cat: 9, _pad: 0 },
    ScenarioRec { hash: 0x0C7F9D6Fu32, name_off: 12605, name_len: 24, cat: 9, _pad: 0 },
    ScenarioRec { hash: 0xAA84BF09u32, name_off: 12629, name_len: 24, cat: 9, _pad: 0 },
    ScenarioRec { hash: 0xAAB38CF3u32, name_off: 12653, name_len: 25, cat: 9, _pad: 0 },
    ScenarioRec { hash: 0x3A3DEBC6u32, name_off: 12678, name_len: 14, cat: 9, _pad: 0 },
    ScenarioRec { hash: 0xEDFDA589u32, name_off: 12692, name_len: 21, cat: 9, _pad: 0 },
    ScenarioRec { hash: 0x45E20082u32, name_off: 12713, name_len: 22, cat: 9, _pad: 0 },
    ScenarioRec { hash: 0x889397D6u32, name_off: 12735, name_len: 15, cat: 9, _pad: 0 },
    ScenarioRec { hash: 0xD6A61A28u32, name_off: 12750, name_len: 20, cat: 9, _pad: 0 },
    ScenarioRec { hash: 0xD3D57C9Du32, name_off: 12770, name_len: 20, cat: 9, _pad: 0 },
    ScenarioRec { hash: 0x0CD5A298u32, name_off: 12790, name_len: 10, cat: 9, _pad: 0 },
    ScenarioRec { hash: 0x2CB2AB0Bu32, name_off: 12800, name_len: 18, cat: 9, _pad: 0 },
    ScenarioRec { hash: 0xB6097F99u32, name_off: 12818, name_len: 43, cat: 9, _pad: 0 },
    ScenarioRec { hash: 0x44E5537Du32, name_off: 12861, name_len: 55, cat: 9, _pad: 0 },
    ScenarioRec { hash: 0xCD6E317Du32, name_off: 12916, name_len: 45, cat: 9, _pad: 0 },
    ScenarioRec { hash: 0xCBF5A016u32, name_off: 12961, name_len: 45, cat: 9, _pad: 0 },
    ScenarioRec { hash: 0x6D37569Eu32, name_off: 13006, name_len: 46, cat: 9, _pad: 0 },
    ScenarioRec { hash: 0x7AFE51BEu32, name_off: 13052, name_len: 43, cat: 9, _pad: 0 },
    ScenarioRec { hash: 0x411D26CAu32, name_off: 13095, name_len: 44, cat: 9, _pad: 0 },
    ScenarioRec { hash: 0x191D11E7u32, name_off: 13139, name_len: 50, cat: 9, _pad: 0 },
    ScenarioRec { hash: 0x6E8D20ECu32, name_off: 13189, name_len: 55, cat: 9, _pad: 0 },
    ScenarioRec { hash: 0xF76951B9u32, name_off: 13244, name_len: 46, cat: 9, _pad: 0 },
    ScenarioRec { hash: 0x4A31A333u32, name_off: 13290, name_len: 55, cat: 9, _pad: 0 },
    ScenarioRec { hash: 0xD12B62F9u32, name_off: 13345, name_len: 43, cat: 9, _pad: 0 },
    ScenarioRec { hash: 0x3B56F719u32, name_off: 13388, name_len: 49, cat: 9, _pad: 0 },
    ScenarioRec { hash: 0x2FE32222u32, name_off: 13437, name_len: 46, cat: 9, _pad: 0 },
    ScenarioRec { hash: 0x3885ECF7u32, name_off: 13483, name_len: 56, cat: 9, _pad: 0 },
    ScenarioRec { hash: 0x90D164B9u32, name_off: 13539, name_len: 35, cat: 9, _pad: 0 },
    ScenarioRec { hash: 0xC68DBA5Fu32, name_off: 13574, name_len: 39, cat: 9, _pad: 0 },
    ScenarioRec { hash: 0x41AF9245u32, name_off: 13613, name_len: 30, cat: 9, _pad: 0 },
    ScenarioRec { hash: 0xA288F3F5u32, name_off: 13643, name_len: 31, cat: 9, _pad: 0 },
    ScenarioRec { hash: 0xE5C6C249u32, name_off: 13674, name_len: 47, cat: 9, _pad: 0 },
    ScenarioRec { hash: 0x43C4FD52u32, name_off: 13721, name_len: 56, cat: 9, _pad: 0 },
    ScenarioRec { hash: 0xD764A948u32, name_off: 13777, name_len: 14, cat: 9, _pad: 0 },
    ScenarioRec { hash: 0xA1D77BBFu32, name_off: 13791, name_len: 15, cat: 9, _pad: 0 },
    ScenarioRec { hash: 0x9BA104C1u32, name_off: 13806, name_len: 27, cat: 9, _pad: 0 },
    ScenarioRec { hash: 0x35664C23u32, name_off: 13833, name_len: 23, cat: 9, _pad: 0 },
    ScenarioRec { hash: 0x88E358CBu32, name_off: 13856, name_len: 23, cat: 9, _pad: 0 },
    ScenarioRec { hash: 0x0EAC458Du32, name_off: 13879, name_len: 23, cat: 9, _pad: 0 },
    ScenarioRec { hash: 0x61A3A255u32, name_off: 13902, name_len: 36, cat: 9, _pad: 0 },
    ScenarioRec { hash: 0xED7EF674u32, name_off: 13938, name_len: 34, cat: 9, _pad: 0 },
    ScenarioRec { hash: 0xD5ABED22u32, name_off: 13972, name_len: 37, cat: 9, _pad: 0 },
    ScenarioRec { hash: 0x3EE4A4DEu32, name_off: 14009, name_len: 35, cat: 9, _pad: 0 },
    ScenarioRec { hash: 0x60176CDAu32, name_off: 14044, name_len: 52, cat: 9, _pad: 0 },
    ScenarioRec { hash: 0xB657341Bu32, name_off: 14096, name_len: 51, cat: 9, _pad: 0 },
    ScenarioRec { hash: 0x0E07919Au32, name_off: 14147, name_len: 59, cat: 9, _pad: 0 },
    ScenarioRec { hash: 0x20ACAC6Au32, name_off: 14206, name_len: 30, cat: 9, _pad: 0 },
    ScenarioRec { hash: 0xA7F5B007u32, name_off: 14236, name_len: 44, cat: 9, _pad: 0 },
    ScenarioRec { hash: 0x98198657u32, name_off: 14280, name_len: 38, cat: 9, _pad: 0 },
    ScenarioRec { hash: 0xCE7F7450u32, name_off: 14318, name_len: 5, cat: 1, _pad: 0 },
    ScenarioRec { hash: 0x663E823Fu32, name_off: 14323, name_len: 24, cat: 1, _pad: 0 },
    ScenarioRec { hash: 0x240964F6u32, name_off: 14347, name_len: 18, cat: 1, _pad: 0 },
    ScenarioRec { hash: 0x209CE39Du32, name_off: 14365, name_len: 27, cat: 1, _pad: 0 },
    ScenarioRec { hash: 0xC62144F0u32, name_off: 14392, name_len: 33, cat: 1, _pad: 0 },
    ScenarioRec { hash: 0xF468EA13u32, name_off: 14425, name_len: 25, cat: 1, _pad: 0 },
    ScenarioRec { hash: 0xF923C1BBu32, name_off: 14450, name_len: 23, cat: 1, _pad: 0 },
    ScenarioRec { hash: 0xF37E3366u32, name_off: 14473, name_len: 22, cat: 1, _pad: 0 },
    ScenarioRec { hash: 0x9DFF1839u32, name_off: 14495, name_len: 17, cat: 1, _pad: 0 },
    ScenarioRec { hash: 0x8EFE1A7Du32, name_off: 14512, name_len: 25, cat: 1, _pad: 0 },
    ScenarioRec { hash: 0x7D7D1A98u32, name_off: 14537, name_len: 22, cat: 1, _pad: 0 },
    ScenarioRec { hash: 0xD09D982Du32, name_off: 14559, name_len: 22, cat: 1, _pad: 0 },
    ScenarioRec { hash: 0x254CE80Au32, name_off: 14581, name_len: 19, cat: 1, _pad: 0 },
    ScenarioRec { hash: 0x1B0344F7u32, name_off: 14600, name_len: 20, cat: 1, _pad: 0 },
    ScenarioRec { hash: 0x281E9F1Eu32, name_off: 14620, name_len: 13, cat: 1, _pad: 0 },
    ScenarioRec { hash: 0x7A36875Au32, name_off: 14633, name_len: 23, cat: 1, _pad: 0 },
    ScenarioRec { hash: 0xA98783F1u32, name_off: 14656, name_len: 16, cat: 1, _pad: 0 },
    ScenarioRec { hash: 0xF7356024u32, name_off: 14672, name_len: 23, cat: 1, _pad: 0 },
    ScenarioRec { hash: 0x8DCC66ADu32, name_off: 14695, name_len: 32, cat: 1, _pad: 0 },
    ScenarioRec { hash: 0x966B6182u32, name_off: 14727, name_len: 30, cat: 1, _pad: 0 },
    ScenarioRec { hash: 0x68299154u32, name_off: 14757, name_len: 25, cat: 1, _pad: 0 },
    ScenarioRec { hash: 0xFED8352Fu32, name_off: 14782, name_len: 28, cat: 1, _pad: 0 },
    ScenarioRec { hash: 0xE7FE060Bu32, name_off: 14810, name_len: 15, cat: 1, _pad: 0 },
    ScenarioRec { hash: 0x739EC644u32, name_off: 14825, name_len: 12, cat: 1, _pad: 0 },
    ScenarioRec { hash: 0x0B063999u32, name_off: 14837, name_len: 18, cat: 1, _pad: 0 },
    ScenarioRec { hash: 0x4F0067B6u32, name_off: 14855, name_len: 18, cat: 1, _pad: 0 },
    ScenarioRec { hash: 0xBAE80858u32, name_off: 14873, name_len: 16, cat: 1, _pad: 0 },
    ScenarioRec { hash: 0xAFD0179Du32, name_off: 14889, name_len: 20, cat: 1, _pad: 0 },
    ScenarioRec { hash: 0x36D38CE5u32, name_off: 14909, name_len: 32, cat: 1, _pad: 0 },
    ScenarioRec { hash: 0x65DD0BBCu32, name_off: 14941, name_len: 18, cat: 1, _pad: 0 },
    ScenarioRec { hash: 0xC1B4D5A9u32, name_off: 14959, name_len: 18, cat: 1, _pad: 0 },
    ScenarioRec { hash: 0x0CD3EC7Bu32, name_off: 14977, name_len: 30, cat: 1, _pad: 0 },
    ScenarioRec { hash: 0x435A0DA1u32, name_off: 15007, name_len: 19, cat: 1, _pad: 0 },
    ScenarioRec { hash: 0xD5BA327Du32, name_off: 15026, name_len: 26, cat: 1, _pad: 0 },
    ScenarioRec { hash: 0x04D8A3ABu32, name_off: 15052, name_len: 27, cat: 1, _pad: 0 },
    ScenarioRec { hash: 0x6C65611Fu32, name_off: 15079, name_len: 31, cat: 1, _pad: 0 },
    ScenarioRec { hash: 0x16A3A5B3u32, name_off: 15110, name_len: 27, cat: 1, _pad: 0 },
    ScenarioRec { hash: 0x3F8BB89Eu32, name_off: 15137, name_len: 23, cat: 1, _pad: 0 },
    ScenarioRec { hash: 0x478E9675u32, name_off: 15160, name_len: 21, cat: 1, _pad: 0 },
    ScenarioRec { hash: 0x42F05C9Bu32, name_off: 15181, name_len: 25, cat: 1, _pad: 0 },
    ScenarioRec { hash: 0x1C1FF1BAu32, name_off: 15206, name_len: 32, cat: 1, _pad: 0 },
    ScenarioRec { hash: 0x49BEC0A6u32, name_off: 15238, name_len: 22, cat: 1, _pad: 0 },
    ScenarioRec { hash: 0xEC6DDEF7u32, name_off: 15260, name_len: 30, cat: 1, _pad: 0 },
    ScenarioRec { hash: 0xA9227024u32, name_off: 15290, name_len: 24, cat: 1, _pad: 0 },
    ScenarioRec { hash: 0x24B4D1A8u32, name_off: 15314, name_len: 23, cat: 1, _pad: 0 },
    ScenarioRec { hash: 0x2D4B22B4u32, name_off: 15337, name_len: 23, cat: 1, _pad: 0 },
    ScenarioRec { hash: 0xCB4A4E11u32, name_off: 15360, name_len: 29, cat: 1, _pad: 0 },
    ScenarioRec { hash: 0x07A03705u32, name_off: 15389, name_len: 28, cat: 1, _pad: 0 },
    ScenarioRec { hash: 0x1A94DC17u32, name_off: 15417, name_len: 28, cat: 1, _pad: 0 },
    ScenarioRec { hash: 0x332BA4D4u32, name_off: 15445, name_len: 28, cat: 1, _pad: 0 },
    ScenarioRec { hash: 0x74D2C4DAu32, name_off: 15473, name_len: 25, cat: 1, _pad: 0 },
    ScenarioRec { hash: 0x0DEB24D1u32, name_off: 15498, name_len: 37, cat: 1, _pad: 0 },
    ScenarioRec { hash: 0x707F6DA9u32, name_off: 15535, name_len: 37, cat: 1, _pad: 0 },
    ScenarioRec { hash: 0x65C8DA5Au32, name_off: 15572, name_len: 32, cat: 1, _pad: 0 },
    ScenarioRec { hash: 0xF5477A44u32, name_off: 15604, name_len: 28, cat: 1, _pad: 0 },
    ScenarioRec { hash: 0xCF4E5ECEu32, name_off: 15632, name_len: 28, cat: 1, _pad: 0 },
    ScenarioRec { hash: 0xC8C29E86u32, name_off: 15660, name_len: 23, cat: 1, _pad: 0 },
    ScenarioRec { hash: 0x77B9DB1Cu32, name_off: 15683, name_len: 22, cat: 1, _pad: 0 },
    ScenarioRec { hash: 0x562CB17Du32, name_off: 15705, name_len: 22, cat: 1, _pad: 0 },
    ScenarioRec { hash: 0xD6B091A2u32, name_off: 15727, name_len: 38, cat: 1, _pad: 0 },
    ScenarioRec { hash: 0x56700DD7u32, name_off: 15765, name_len: 37, cat: 1, _pad: 0 },
    ScenarioRec { hash: 0x110F689Au32, name_off: 15802, name_len: 33, cat: 1, _pad: 0 },
    ScenarioRec { hash: 0x53C30AFBu32, name_off: 15835, name_len: 39, cat: 1, _pad: 0 },
    ScenarioRec { hash: 0x1A2F6C3Cu32, name_off: 15874, name_len: 28, cat: 1, _pad: 0 },
    ScenarioRec { hash: 0xC698A304u32, name_off: 15902, name_len: 27, cat: 1, _pad: 0 },
    ScenarioRec { hash: 0xDDE17995u32, name_off: 15929, name_len: 28, cat: 1, _pad: 0 },
    ScenarioRec { hash: 0x1C597AC0u32, name_off: 15957, name_len: 27, cat: 1, _pad: 0 },
    ScenarioRec { hash: 0x4C3FB54Fu32, name_off: 15984, name_len: 27, cat: 1, _pad: 0 },
    ScenarioRec { hash: 0xF07EF94Fu32, name_off: 16011, name_len: 27, cat: 1, _pad: 0 },
    ScenarioRec { hash: 0x7801796Bu32, name_off: 16038, name_len: 22, cat: 1, _pad: 0 },
    ScenarioRec { hash: 0x34958448u32, name_off: 16060, name_len: 21, cat: 1, _pad: 0 },
    ScenarioRec { hash: 0x2FA1F412u32, name_off: 16081, name_len: 21, cat: 1, _pad: 0 },
    ScenarioRec { hash: 0x6BDDE801u32, name_off: 16102, name_len: 21, cat: 1, _pad: 0 },
    ScenarioRec { hash: 0xD5B73992u32, name_off: 16123, name_len: 27, cat: 1, _pad: 0 },
    ScenarioRec { hash: 0x183B34EEu32, name_off: 16150, name_len: 26, cat: 1, _pad: 0 },
    ScenarioRec { hash: 0xEF048FFDu32, name_off: 16176, name_len: 26, cat: 1, _pad: 0 },
    ScenarioRec { hash: 0x777E1C7Eu32, name_off: 16202, name_len: 26, cat: 1, _pad: 0 },
    ScenarioRec { hash: 0x2C16D55Cu32, name_off: 16228, name_len: 32, cat: 1, _pad: 0 },
    ScenarioRec { hash: 0x92372543u32, name_off: 16260, name_len: 31, cat: 1, _pad: 0 },
    ScenarioRec { hash: 0x554C8154u32, name_off: 16291, name_len: 30, cat: 1, _pad: 0 },
    ScenarioRec { hash: 0x9C030B20u32, name_off: 16321, name_len: 30, cat: 1, _pad: 0 },
    ScenarioRec { hash: 0xC3ED327Fu32, name_off: 16351, name_len: 35, cat: 1, _pad: 0 },
    ScenarioRec { hash: 0xBC467459u32, name_off: 16386, name_len: 34, cat: 1, _pad: 0 },
    ScenarioRec { hash: 0x456735B1u32, name_off: 16420, name_len: 34, cat: 1, _pad: 0 },
    ScenarioRec { hash: 0xB99AA242u32, name_off: 16454, name_len: 34, cat: 1, _pad: 0 },
    ScenarioRec { hash: 0xAF92DD46u32, name_off: 16488, name_len: 24, cat: 1, _pad: 0 },
    ScenarioRec { hash: 0x431C74E2u32, name_off: 16512, name_len: 23, cat: 1, _pad: 0 },
    ScenarioRec { hash: 0xFC243571u32, name_off: 16535, name_len: 23, cat: 1, _pad: 0 },
    ScenarioRec { hash: 0x7785B0CEu32, name_off: 16558, name_len: 23, cat: 1, _pad: 0 },
    ScenarioRec { hash: 0xEB184842u32, name_off: 16581, name_len: 29, cat: 1, _pad: 0 },
    ScenarioRec { hash: 0x05FC4868u32, name_off: 16610, name_len: 28, cat: 1, _pad: 0 },
    ScenarioRec { hash: 0xD447AFE4u32, name_off: 16638, name_len: 28, cat: 1, _pad: 0 },
    ScenarioRec { hash: 0x84B11560u32, name_off: 16666, name_len: 28, cat: 1, _pad: 0 },
    ScenarioRec { hash: 0xF9532E23u32, name_off: 16694, name_len: 18, cat: 1, _pad: 0 },
    ScenarioRec { hash: 0x4EDF0519u32, name_off: 16712, name_len: 17, cat: 1, _pad: 0 },
    ScenarioRec { hash: 0x68AA60CBu32, name_off: 16729, name_len: 12, cat: 1, _pad: 0 },
    ScenarioRec { hash: 0xF65E45FBu32, name_off: 16741, name_len: 22, cat: 1, _pad: 0 },
    ScenarioRec { hash: 0x3F43F172u32, name_off: 16763, name_len: 18, cat: 1, _pad: 0 },
    ScenarioRec { hash: 0xC5F4E955u32, name_off: 16781, name_len: 21, cat: 1, _pad: 0 },
    ScenarioRec { hash: 0x66013227u32, name_off: 16802, name_len: 27, cat: 1, _pad: 0 },
    ScenarioRec { hash: 0x21DB11A2u32, name_off: 16829, name_len: 21, cat: 1, _pad: 0 },
    ScenarioRec { hash: 0xA399EA23u32, name_off: 16850, name_len: 23, cat: 1, _pad: 0 },
    ScenarioRec { hash: 0xCFC20DF1u32, name_off: 16873, name_len: 16, cat: 1, _pad: 0 },
    ScenarioRec { hash: 0x9BD450A8u32, name_off: 16889, name_len: 14, cat: 1, _pad: 0 },
    ScenarioRec { hash: 0x08F52994u32, name_off: 16903, name_len: 13, cat: 1, _pad: 0 },
    ScenarioRec { hash: 0x219B88D6u32, name_off: 16916, name_len: 14, cat: 1, _pad: 0 },
    ScenarioRec { hash: 0x5C7082E0u32, name_off: 16930, name_len: 23, cat: 1, _pad: 0 },
    ScenarioRec { hash: 0x15D77D4Cu32, name_off: 16953, name_len: 18, cat: 1, _pad: 0 },
    ScenarioRec { hash: 0xD74B1EF9u32, name_off: 16971, name_len: 20, cat: 1, _pad: 0 },
    ScenarioRec { hash: 0xF9BC476Cu32, name_off: 16991, name_len: 21, cat: 1, _pad: 0 },
    ScenarioRec { hash: 0xC7D108B4u32, name_off: 17012, name_len: 21, cat: 1, _pad: 0 },
    ScenarioRec { hash: 0x6FCA9678u32, name_off: 17033, name_len: 30, cat: 1, _pad: 0 },
    ScenarioRec { hash: 0x8FB274F4u32, name_off: 17063, name_len: 18, cat: 1, _pad: 0 },
    ScenarioRec { hash: 0x2705AAFAu32, name_off: 17081, name_len: 24, cat: 1, _pad: 0 },
    ScenarioRec { hash: 0xAD5C9085u32, name_off: 17105, name_len: 20, cat: 1, _pad: 0 },
    ScenarioRec { hash: 0x9315BEADu32, name_off: 17125, name_len: 18, cat: 1, _pad: 0 },
    ScenarioRec { hash: 0xD1BA5830u32, name_off: 17143, name_len: 20, cat: 1, _pad: 0 },
    ScenarioRec { hash: 0x802A21FAu32, name_off: 17163, name_len: 19, cat: 1, _pad: 0 },
    ScenarioRec { hash: 0x15354050u32, name_off: 17182, name_len: 20, cat: 1, _pad: 0 },
    ScenarioRec { hash: 0xF71F5EFFu32, name_off: 17202, name_len: 16, cat: 1, _pad: 0 },
    ScenarioRec { hash: 0xCEAEE720u32, name_off: 17218, name_len: 10, cat: 1, _pad: 0 },
    ScenarioRec { hash: 0x392DFEC2u32, name_off: 17228, name_len: 13, cat: 1, _pad: 0 },
    ScenarioRec { hash: 0xA1784D18u32, name_off: 17241, name_len: 14, cat: 1, _pad: 0 },
    ScenarioRec { hash: 0x2CD80E44u32, name_off: 17255, name_len: 38, cat: 1, _pad: 0 },
    ScenarioRec { hash: 0x65A77D70u32, name_off: 17293, name_len: 25, cat: 1, _pad: 0 },
    ScenarioRec { hash: 0x71B2E70Eu32, name_off: 17318, name_len: 20, cat: 1, _pad: 0 },
    ScenarioRec { hash: 0x91CDDBB7u32, name_off: 17338, name_len: 17, cat: 1, _pad: 0 },
    ScenarioRec { hash: 0x49C67393u32, name_off: 17355, name_len: 27, cat: 1, _pad: 0 },
    ScenarioRec { hash: 0x1F808E07u32, name_off: 17382, name_len: 22, cat: 1, _pad: 0 },
    ScenarioRec { hash: 0x7105A9DFu32, name_off: 17404, name_len: 31, cat: 1, _pad: 0 },
    ScenarioRec { hash: 0x4902EAC8u32, name_off: 17435, name_len: 20, cat: 1, _pad: 0 },
    ScenarioRec { hash: 0x9A394245u32, name_off: 17455, name_len: 18, cat: 1, _pad: 0 },
    ScenarioRec { hash: 0x2BAB131Eu32, name_off: 17473, name_len: 16, cat: 1, _pad: 0 },
    ScenarioRec { hash: 0x002EFCE3u32, name_off: 17489, name_len: 22, cat: 1, _pad: 0 },
    ScenarioRec { hash: 0xA1FE7ED0u32, name_off: 17511, name_len: 10, cat: 1, _pad: 0 },
    ScenarioRec { hash: 0x797321EBu32, name_off: 17521, name_len: 19, cat: 1, _pad: 0 },
    ScenarioRec { hash: 0x9D696A5Au32, name_off: 17540, name_len: 19, cat: 1, _pad: 0 },
    ScenarioRec { hash: 0x37B14947u32, name_off: 17559, name_len: 11, cat: 1, _pad: 0 },
    ScenarioRec { hash: 0x45252D74u32, name_off: 17570, name_len: 20, cat: 1, _pad: 0 },
    ScenarioRec { hash: 0x06F53FB5u32, name_off: 17590, name_len: 30, cat: 1, _pad: 0 },
    ScenarioRec { hash: 0x2380A8BFu32, name_off: 17620, name_len: 17, cat: 1, _pad: 0 },
    ScenarioRec { hash: 0x53C5566Fu32, name_off: 17637, name_len: 12, cat: 1, _pad: 0 },
    ScenarioRec { hash: 0xE6A22895u32, name_off: 17649, name_len: 25, cat: 1, _pad: 0 },
    ScenarioRec { hash: 0x2C43D2FFu32, name_off: 17674, name_len: 18, cat: 1, _pad: 0 },
    ScenarioRec { hash: 0x9C6DD335u32, name_off: 17692, name_len: 21, cat: 1, _pad: 0 },
    ScenarioRec { hash: 0x9D68B197u32, name_off: 17713, name_len: 17, cat: 1, _pad: 0 },
    ScenarioRec { hash: 0x72CD03E6u32, name_off: 17730, name_len: 13, cat: 1, _pad: 0 },
    ScenarioRec { hash: 0x151CCB19u32, name_off: 17743, name_len: 15, cat: 1, _pad: 0 },
    ScenarioRec { hash: 0x65591ABBu32, name_off: 17758, name_len: 14, cat: 1, _pad: 0 },
    ScenarioRec { hash: 0xD9FB3C93u32, name_off: 17772, name_len: 19, cat: 1, _pad: 0 },
    ScenarioRec { hash: 0x1A3AB9C6u32, name_off: 17791, name_len: 25, cat: 1, _pad: 0 },
    ScenarioRec { hash: 0x5D59F505u32, name_off: 17816, name_len: 24, cat: 1, _pad: 0 },
    ScenarioRec { hash: 0xD12777CEu32, name_off: 17840, name_len: 26, cat: 1, _pad: 0 },
    ScenarioRec { hash: 0x359B2A4Bu32, name_off: 17866, name_len: 27, cat: 1, _pad: 0 },
    ScenarioRec { hash: 0x5AD7D015u32, name_off: 17893, name_len: 25, cat: 1, _pad: 0 },
    ScenarioRec { hash: 0x671519D0u32, name_off: 17918, name_len: 13, cat: 1, _pad: 0 },
    ScenarioRec { hash: 0xDB4724A2u32, name_off: 17931, name_len: 16, cat: 1, _pad: 0 },
    ScenarioRec { hash: 0x5FD414D0u32, name_off: 17947, name_len: 12, cat: 1, _pad: 0 },
    ScenarioRec { hash: 0xC6315488u32, name_off: 17959, name_len: 11, cat: 1, _pad: 0 },
    ScenarioRec { hash: 0xF585EC47u32, name_off: 17970, name_len: 27, cat: 1, _pad: 0 },
    ScenarioRec { hash: 0x44A13EDAu32, name_off: 17997, name_len: 24, cat: 1, _pad: 0 },
    ScenarioRec { hash: 0xE4166A86u32, name_off: 18021, name_len: 19, cat: 1, _pad: 0 },
    ScenarioRec { hash: 0x87E0781Fu32, name_off: 18040, name_len: 30, cat: 1, _pad: 0 },
    ScenarioRec { hash: 0x34609DACu32, name_off: 18070, name_len: 21, cat: 1, _pad: 0 },
    ScenarioRec { hash: 0x65FE0872u32, name_off: 18091, name_len: 36, cat: 6, _pad: 0 },
    ScenarioRec { hash: 0xD7B1F44Eu32, name_off: 18127, name_len: 28, cat: 6, _pad: 0 },
    ScenarioRec { hash: 0x88E7CF39u32, name_off: 18155, name_len: 28, cat: 6, _pad: 0 },
    ScenarioRec { hash: 0x9B61598Cu32, name_off: 18183, name_len: 39, cat: 6, _pad: 0 },
    ScenarioRec { hash: 0xD2EF469Du32, name_off: 18222, name_len: 39, cat: 6, _pad: 0 },
    ScenarioRec { hash: 0x841634ABu32, name_off: 18261, name_len: 45, cat: 6, _pad: 0 },
    ScenarioRec { hash: 0x7BD2E9EBu32, name_off: 18306, name_len: 45, cat: 6, _pad: 0 },
    ScenarioRec { hash: 0x32F6586Au32, name_off: 18351, name_len: 50, cat: 6, _pad: 0 },
    ScenarioRec { hash: 0x26DF0A58u32, name_off: 18401, name_len: 32, cat: 6, _pad: 0 },
    ScenarioRec { hash: 0x1C213B2Eu32, name_off: 18433, name_len: 42, cat: 6, _pad: 0 },
    ScenarioRec { hash: 0x22255A42u32, name_off: 18475, name_len: 38, cat: 6, _pad: 0 },
    ScenarioRec { hash: 0x91698223u32, name_off: 18513, name_len: 43, cat: 6, _pad: 0 },
    ScenarioRec { hash: 0x102BC798u32, name_off: 18556, name_len: 43, cat: 6, _pad: 0 },
    ScenarioRec { hash: 0x6AE9B31Au32, name_off: 18599, name_len: 44, cat: 6, _pad: 0 },
    ScenarioRec { hash: 0x90CD4BBEu32, name_off: 18643, name_len: 37, cat: 6, _pad: 0 },
    ScenarioRec { hash: 0xF4BCF4D1u32, name_off: 18680, name_len: 42, cat: 6, _pad: 0 },
    ScenarioRec { hash: 0x31FCF7D8u32, name_off: 18722, name_len: 47, cat: 6, _pad: 0 },
    ScenarioRec { hash: 0xAD3F9B58u32, name_off: 18769, name_len: 35, cat: 6, _pad: 0 },
    ScenarioRec { hash: 0xAB3E7958u32, name_off: 18804, name_len: 41, cat: 6, _pad: 0 },
    ScenarioRec { hash: 0x6125B52Du32, name_off: 18845, name_len: 34, cat: 6, _pad: 0 },
    ScenarioRec { hash: 0xFB7E88ACu32, name_off: 18879, name_len: 34, cat: 6, _pad: 0 },
    ScenarioRec { hash: 0x089650EEu32, name_off: 18913, name_len: 32, cat: 6, _pad: 0 },
    ScenarioRec { hash: 0x3032023Eu32, name_off: 18945, name_len: 33, cat: 6, _pad: 0 },
    ScenarioRec { hash: 0xB5371BC9u32, name_off: 18978, name_len: 39, cat: 6, _pad: 0 },
    ScenarioRec { hash: 0x700B3686u32, name_off: 19017, name_len: 40, cat: 6, _pad: 0 },
    ScenarioRec { hash: 0xC1FF2052u32, name_off: 19057, name_len: 40, cat: 6, _pad: 0 },
    ScenarioRec { hash: 0x1005DBC8u32, name_off: 19097, name_len: 41, cat: 6, _pad: 0 },
    ScenarioRec { hash: 0xF6C521B4u32, name_off: 19138, name_len: 42, cat: 6, _pad: 0 },
    ScenarioRec { hash: 0xE430AD4Cu32, name_off: 19180, name_len: 36, cat: 6, _pad: 0 },
    ScenarioRec { hash: 0x1AADBD34u32, name_off: 19216, name_len: 35, cat: 6, _pad: 0 },
    ScenarioRec { hash: 0xA23C560Au32, name_off: 19251, name_len: 45, cat: 6, _pad: 0 },
    ScenarioRec { hash: 0x0BE92A15u32, name_off: 19296, name_len: 46, cat: 6, _pad: 0 },
    ScenarioRec { hash: 0x75B7A5C7u32, name_off: 19342, name_len: 47, cat: 6, _pad: 0 },
    ScenarioRec { hash: 0xE9EA1B00u32, name_off: 19389, name_len: 25, cat: 6, _pad: 0 },
    ScenarioRec { hash: 0x79B66060u32, name_off: 19414, name_len: 35, cat: 6, _pad: 0 },
];

pub static ANIM_PRESETS: [AnimPresetRec; 48] = [
    AnimPresetRec { hash: 0xA9227024u32, name_off: 19449, tag_off: 19477, name_len: 28, tag_len: 5, cat: 0, _pad: 0 },
    AnimPresetRec { hash: 0x2D4B22B4u32, name_off: 19482, tag_off: 19477, name_len: 23, tag_len: 5, cat: 0, _pad: 0 },
    AnimPresetRec { hash: 0xCB4A4E11u32, name_off: 19505, tag_off: 19477, name_len: 21, tag_len: 5, cat: 0, _pad: 0 },
    AnimPresetRec { hash: 0xAF92DD46u32, name_off: 19526, tag_off: 19477, name_len: 27, tag_len: 5, cat: 0, _pad: 0 },
    AnimPresetRec { hash: 0xC3ED327Fu32, name_off: 19553, tag_off: 19477, name_len: 28, tag_len: 5, cat: 0, _pad: 0 },
    AnimPresetRec { hash: 0x7801796Bu32, name_off: 19581, tag_off: 19477, name_len: 25, tag_len: 5, cat: 0, _pad: 0 },
    AnimPresetRec { hash: 0xBEB35F78u32, name_off: 19606, tag_off: 19477, name_len: 18, tag_len: 5, cat: 0, _pad: 0 },
    AnimPresetRec { hash: 0xF0B1025Bu32, name_off: 19624, tag_off: 19645, name_len: 21, tag_len: 2, cat: 0, _pad: 0 },
    AnimPresetRec { hash: 0xCE2530B4u32, name_off: 9154, tag_off: 19647, name_len: 10, tag_len: 3, cat: 1, _pad: 0 },
    AnimPresetRec { hash: 0x3F7716ADu32, name_off: 7616, tag_off: 19647, name_len: 22, tag_len: 3, cat: 1, _pad: 0 },
    AnimPresetRec { hash: 0x1A751DE6u32, name_off: 7705, tag_off: 19647, name_len: 13, tag_len: 3, cat: 1, _pad: 0 },
    AnimPresetRec { hash: 0x4867E9C3u32, name_off: 19650, tag_off: 19647, name_len: 15, tag_len: 3, cat: 1, _pad: 0 },
    AnimPresetRec { hash: 0x780C425Au32, name_off: 19665, tag_off: 19647, name_len: 16, tag_len: 3, cat: 1, _pad: 0 },
    AnimPresetRec { hash: 0x74A70E3Au32, name_off: 10959, tag_off: 19647, name_len: 11, tag_len: 3, cat: 1, _pad: 0 },
    AnimPresetRec { hash: 0xB8843E57u32, name_off: 19681, tag_off: 19705, name_len: 24, tag_len: 6, cat: 1, _pad: 0 },
    AnimPresetRec { hash: 0x53C5566Fu32, name_off: 19711, tag_off: 19726, name_len: 15, tag_len: 5, cat: 2, _pad: 0 },
    AnimPresetRec { hash: 0xE6A22895u32, name_off: 19731, tag_off: 19726, name_len: 22, tag_len: 5, cat: 2, _pad: 0 },
    AnimPresetRec { hash: 0x4226A092u32, name_off: 19753, tag_off: 19726, name_len: 24, tag_len: 5, cat: 2, _pad: 0 },
    AnimPresetRec { hash: 0xAF47382Du32, name_off: 19777, tag_off: 19726, name_len: 27, tag_len: 5, cat: 2, _pad: 0 },
    AnimPresetRec { hash: 0x68AA60CBu32, name_off: 19804, tag_off: 19819, name_len: 15, tag_len: 5, cat: 2, _pad: 0 },
    AnimPresetRec { hash: 0x3F43F172u32, name_off: 19824, tag_off: 19819, name_len: 17, tag_len: 5, cat: 2, _pad: 0 },
    AnimPresetRec { hash: 0x5CA8AF8Cu32, name_off: 19841, tag_off: 19819, name_len: 27, tag_len: 5, cat: 2, _pad: 0 },
    AnimPresetRec { hash: 0xC5B2C76Au32, name_off: 19868, tag_off: 19886, name_len: 18, tag_len: 4, cat: 3, _pad: 0 },
    AnimPresetRec { hash: 0x8B90CC21u32, name_off: 19890, tag_off: 19886, name_len: 27, tag_len: 4, cat: 3, _pad: 0 },
    AnimPresetRec { hash: 0x22244739u32, name_off: 19917, tag_off: 19886, name_len: 23, tag_len: 4, cat: 3, _pad: 0 },
    AnimPresetRec { hash: 0xE947F606u32, name_off: 19940, tag_off: 19886, name_len: 22, tag_len: 4, cat: 3, _pad: 0 },
    AnimPresetRec { hash: 0x240964F6u32, name_off: 19962, tag_off: 19981, name_len: 19, tag_len: 4, cat: 3, _pad: 0 },
    AnimPresetRec { hash: 0xC6315488u32, name_off: 19985, tag_off: 19981, name_len: 18, tag_len: 4, cat: 3, _pad: 0 },
    AnimPresetRec { hash: 0xA98783F1u32, name_off: 20003, tag_off: 20025, name_len: 22, tag_len: 5, cat: 4, _pad: 0 },
    AnimPresetRec { hash: 0x966B6182u32, name_off: 20030, tag_off: 20025, name_len: 18, tag_len: 5, cat: 4, _pad: 0 },
    AnimPresetRec { hash: 0xF7356024u32, name_off: 20048, tag_off: 20025, name_len: 17, tag_len: 5, cat: 4, _pad: 0 },
    AnimPresetRec { hash: 0xBCD362C5u32, name_off: 20065, tag_off: 20025, name_len: 25, tag_len: 5, cat: 4, _pad: 0 },
    AnimPresetRec { hash: 0xCA2CBE6Eu32, name_off: 20090, tag_off: 20111, name_len: 21, tag_len: 4, cat: 4, _pad: 0 },
    AnimPresetRec { hash: 0x90DADCF6u32, name_off: 20115, tag_off: 20139, name_len: 24, tag_len: 6, cat: 4, _pad: 0 },
    AnimPresetRec { hash: 0x3C488CD6u32, name_off: 20145, tag_off: 20168, name_len: 23, tag_len: 3, cat: 5, _pad: 0 },
    AnimPresetRec { hash: 0x30CF8238u32, name_off: 20171, tag_off: 20168, name_len: 22, tag_len: 3, cat: 5, _pad: 0 },
    AnimPresetRec { hash: 0x79245B1Cu32, name_off: 20193, tag_off: 20168, name_len: 19, tag_len: 3, cat: 5, _pad: 0 },
    AnimPresetRec { hash: 0xCA0D442Au32, name_off: 20212, tag_off: 20168, name_len: 25, tag_len: 3, cat: 5, _pad: 0 },
    AnimPresetRec { hash: 0x65591ABBu32, name_off: 20237, tag_off: 20168, name_len: 21, tag_len: 3, cat: 5, _pad: 0 },
    AnimPresetRec { hash: 0xF468EA13u32, name_off: 20258, tag_off: 20168, name_len: 28, tag_len: 3, cat: 5, _pad: 0 },
    AnimPresetRec { hash: 0xF923C1BBu32, name_off: 20286, tag_off: 20168, name_len: 25, tag_len: 3, cat: 5, _pad: 0 },
    AnimPresetRec { hash: 0x8FB274F4u32, name_off: 20311, tag_off: 20337, name_len: 26, tag_len: 5, cat: 6, _pad: 0 },
    AnimPresetRec { hash: 0xAD5C9085u32, name_off: 20342, tag_off: 20337, name_len: 28, tag_len: 5, cat: 6, _pad: 0 },
    AnimPresetRec { hash: 0x797321EBu32, name_off: 20370, tag_off: 20337, name_len: 20, tag_len: 5, cat: 6, _pad: 0 },
    AnimPresetRec { hash: 0x002EFCE3u32, name_off: 20390, tag_off: 20337, name_len: 23, tag_len: 5, cat: 6, _pad: 0 },
    AnimPresetRec { hash: 0x739EC644u32, name_off: 20413, tag_off: 20439, name_len: 26, tag_len: 5, cat: 6, _pad: 0 },
    AnimPresetRec { hash: 0x9DFF1839u32, name_off: 20444, tag_off: 20461, name_len: 17, tag_len: 5, cat: 6, _pad: 0 },
    AnimPresetRec { hash: 0xE7FE060Bu32, name_off: 20466, tag_off: 20461, name_len: 16, tag_len: 5, cat: 6, _pad: 0 },
];
