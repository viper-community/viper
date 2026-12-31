//! Story Flow catalog (266 nodes: 220 named + 46 unnamed) and 105 Script Stages.

pub const STORY_CATEGORIES: [&str; 4] = ["Story", "Contact", "Character", "Task"];
pub const STAGE_TIERS: [&str; 5] = ["VERIFIED", "UNTESTED", "LAUNCHER", "NO THREAD", "CRASH RISK"];

#[repr(C)]
#[derive(Clone, Copy)]
pub struct StoryNodeRec {
    pub node: u32,
    pub title_off: u32,
    pub id_off: u32,
    pub title_len: u8,
    pub id_len: u8,
    pub chapter: u8,
    pub flags: u8,
}

impl StoryNodeRec {
    #[inline]
    pub fn title(&self) -> &'static str {
        super::slice(STRINGS, self.title_off, self.title_len as usize)
    }
    #[inline]
    pub fn id(&self) -> &'static str {
        super::slice(STRINGS, self.id_off, self.id_len as usize)
    }
    #[inline]
    pub fn self_start(&self) -> bool {
        (self.flags & 1) != 0
    }
    #[inline]
    pub fn category_idx(&self) -> usize {
        ((self.flags >> 1) & 3) as usize
    }
    #[inline]
    pub fn category_name(&self) -> &'static str {
        STORY_CATEGORIES[self.category_idx()]
    }
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct ScriptStageRec {
    pub stage1_hash: u32,
    pub script_off: u32,
    pub name_off: u32,
    pub script_len: u8,
    pub name_len: u8,
    pub tier: u8,
    pub flags: u8,
    pub warp_x: f32,
    pub warp_y: f32,
    pub warp_z: f32,
}

impl ScriptStageRec {
    #[inline]
    pub fn script_name(&self) -> &'static str {
        super::slice(STRINGS, self.script_off, self.script_len as usize)
    }
    #[inline]
    pub fn mission_name(&self) -> &'static str {
        super::slice(STRINGS, self.name_off, self.name_len as usize)
    }
    #[inline]
    pub fn has_stage1(&self) -> bool {
        (self.flags & 1) != 0
    }
    #[inline]
    pub fn has_warp(&self) -> bool {
        (self.flags & 2) != 0
    }
    #[inline]
    pub fn tier_badge(&self) -> &'static str {
        STAGE_TIERS[(self.tier as usize).min(4)]
    }
}

static STRINGS: &str = "Prologueint_credint_proloGone Fishingint_chaseBring Out the ChimpGear UpVC OceanariumThe Final FlushJust a ScratchLab Fe\
escom_kbos_shopcsc_eco_whaleThe ChimpathonUnwanted Attentioncom_kbos_colatPipeworkHey Arnold!com_kbos_radrIsland Dreamsc\
sc_trh_chartTreasure Hunter - Rivalscsc_trh_rivalFeng Shuicom_sfh_mvfnFlowers For a LadyIf the Clothes FitKeepsakePick U\
p GroceriesGo Home and SleepComing HomeSkunk Apeology 101Advanced Skunk ApeonomicsAerial Applicationcss_mmgmpRetest Fred\
die's DefensesBuck Meint_bankBumper to Bumpercsc_srs_ropesBuddy...?css_farmtrDown to EarthJutting Cliff MeditationLucia \
Tutorial MeditationRed Rocks MeditationSeaside MeditationSmooth Sand MeditationSwamp MeditationWater Wheel MeditationWat\
erfall MeditationWorn Stone MeditationClear Skiesint_plnshBuilding a Lifecom_sfh_fltpkDay Releasebil_funSwampedint_airDo\
n Gonecom_kbos_cleanRecalibrationho_par_keycoTourist TrapHome Sweet Homebil_houseDischarge Timebil_wheelWhat's in the Ba\
g?mtl_wakeOvernight ChargesJust Moved InAmbulance Chasermtl_ambulGirls' Tripmtl_drivePlay NurseSlam Dunkmtl_painBehind o\
n PaymentsBreakfast Runmtl_montCoffee Breakho_par_frintDodo, Rise!Missing PersonTwin FlamesLucia Tutorial Meditation 02N\
on-Disclosure Agreementcss_ufoaraThrillbilliesmtl_mudVeteran HuntedBrother to Brothercsc_srs_bybstCollect your Dominator\
\x20BuggyTwist Wrist, Smash, Grabcsc_drt_cnvyPick Up the TransgressorPick Up the Kit CarPick Up the Mamba GTPick Up the Ria\
taPick Up the DeviantMeditation OutroAfternoon Delightmtl_contChecking OutWelcome to Vice Cityclb_meetCollect your '55 V\
apid StanierThe Unknown StuntmanTrial by TireDealer's Choiceclb_dealSAY YES TO YIELDQuit Your Job, Sell Your HouseAudaCi\
ty Stunts: DowntownAudaCity Stunts: VCIACatching a Whalecsc_stu_planeThe AudaCitycsc_stu_partyDubious Provenanceant_srch\
ant_giveExplore Capri Togetherant_chaseMami Knows Bestcsc_mom_flipBoobie Timecom_cbo_cbintTyronecom_deal_intrMeet the He\
dersrob_vehClimbing the CellerichainMaritime Disputescsc_trh_planePEACH!csc_mlm_initiRead the LabelPuff Puff Passcsc_mlm\
_wrhsHere, Kitty KittyCar ServiceCollect your Venturas BLVD ElegyFirst Impressionsrob_driveTop Billingclb_scuffCrosstown\
\x20TrafficCredit Checkrob_bankMall Ratscsc_drt_mallThe Impalercsc_drt_prepHometown Heroescsc_drt_finalCaught Slippingbil_r\
edRide or Dieclb_stealSinfrontera National Bankban_setupSecurity Expertban_rescuCompany Propertyban_exploSafe Wordban_sa\
feThe Missing Linkban_carteCootiesclb_videoPick Up ShaynaThe Last Mile: Backseat PilotThe Last Mile: Stormy WeatherThe L\
ast Mile: Over and OutSouth Leonida Real Estatecsc_mom_msevnHidden Chargesban_pkbmbBricked Upclb_towerThe Cartel Heistba\
n_finalOcean Beachmny_hotelAnother Lifesfh_taxiTip Line PhotoLawyer Upcsc_dig_dataHeavy Liftingair_tailBad Driver!It's a\
\x20Date!Company Carsmny_carParty Hardmny_partyPhoto/Shootclb_heliDelivery Daycom_show_trailerDre'Quan's GiftMaking Gainzai\
r_trainRisen From the AshesBlood Sweat and Gearcom_up_bbworWatch Itclb_promoToo Much Baggageair_scopeAdventures in Babys\
ittingmny_escrtChild's PlayAmateur Hourair_busCash Injectionsair_beachFresh Evidenceclb_eviDirty Workair_gangmny_kidnpPo\
wer Playair_truckClose Surveillanceair_droneDelivery Methodair_hackTeam Buildingair_recruFully CateredHeadlinersclb_part\
yVCIA TakedownSunsetrob_deathStarting From Zerobil_confrBird in the Handcoa_helisTaking Libertiesbil_bossVC Babybil_preg\
Doggie Bagcoa_dogOperation Savage Glorycoa_shipcoa_raidHonest Abebil_lawProtective Custodybil_preciThe End of the Roadmo\
neyescortairportheistbondbussafehousetaxiflashbackmotelmanagercopscoastguardstealhelisbodybuilderworkoutcubanintromotelm\
ontageclubtowerblockintrobankaccountsafehouseflatpackfurniturerobbergetawaydriverprepairportheistbondbeachbillionairered\
billionairemotelmoneykidnappilotrecoverstashClean Up After Donnieintroplaneshepherdairportheistdronehangoutpartnerfreero\
amintrointroprisonmny_car_livebankheistprepacquireexplosivesclubvideocredit_checkrobberboatchasebillionairefunclubdealsh\
owroomtrailercardeliverairportheistdatahackairportheistgangintegrationbillionairewheelchairescapecoastguardsnifferdogkey\
sbosscleanupkeysbossplanedinnerdateantiquechaseDubious Provenance (Chase)antiquegiveDubious Provenance (Give)antiqueintr\
oDubious Provenance (Intro)antiquerecoverDubious Provenance (Recover)antiquesearchDubious Provenance (Search)safehousemo\
vefurniturerobbergetawaydriverclubgetevidenceairportheistcateringtruckgunshoptutorialmoteldrivetotowngone_fishingclublau\
nchpartyairportheisttailbodybuildersdealermissingpersonkeysbossradarstationbankheistpreppickupbombsbillionairehouseattac\
kbillionairevisitlawyertreasurehuntercharterkeysmodshoptutorialmotelshoppinglistkeysbossshoprentdirtdiggerdatatheftairpo\
rtheisttrainingmontageluciasmomhousefliprobbergetvehiclemechanicintroMosesmoneyhotelmeetcoastguardcargoshipmotelspeaktom\
anagermoneypartyhardclubhelikeysbossneighborrentmotelcheckairportheistarmouredtruckintrocreditsPrologue (Credits)intropr\
ologuePrologue (Stage 1)billionaireprecinctassaulthangoutpartnerkeyscookoutclubstealcarbankheistprepstealsafebankheistpr\
eprescuesafecrackerbankheistsetupslam_dunkluciasmomm7dealersyntheticscookSpin on Thisbillionaireconfrontrobberdeathambus\
hintroairboatsyntheticslabTake Out Kitty LitterbillionairemeetbossairportheistrecruitbankheistfinalebillionairefinaleThe\
\x20End of the Road (Finale)billionairepenthouseThe End of the Road (Penthouse)finalecontinueThe End of the Road (Continue)\
bankheistprepcartelkidnapmotelmudclubairportheistscopeclubscufflebillionairepickupdirtracerconvoyrobberydealerintrokeysb\
osscarcollateralbillionairepregnantairportheistfinaleclubpromoterclubmeetmotelwakeup";

pub static STORY_NODES: [StoryNodeRec; 266] = [
    StoryNodeRec { node: 0x5C26B547u32, title_off: 0, id_off: 8, title_len: 8, id_len: 8, chapter: 1, flags: 1 },
    StoryNodeRec { node: 0x92396B93u32, title_off: 0, id_off: 16, title_len: 8, id_len: 9, chapter: 1, flags: 1 },
    StoryNodeRec { node: 0x8584206Eu32, title_off: 25, id_off: 37, title_len: 12, id_len: 9, chapter: 1, flags: 1 },
    StoryNodeRec { node: 0xCA9FE4B1u32, title_off: 46, id_off: 46, title_len: 0, id_len: 0, chapter: 1, flags: 5 },
    StoryNodeRec { node: 0xCB438CFAu32, title_off: 46, id_off: 46, title_len: 0, id_len: 0, chapter: 1, flags: 4 },
    StoryNodeRec { node: 0xC52336CAu32, title_off: 46, id_off: 46, title_len: 19, id_len: 0, chapter: 1, flags: 4 },
    StoryNodeRec { node: 0x941FF956u32, title_off: 65, id_off: 46, title_len: 7, id_len: 0, chapter: 1, flags: 6 },
    StoryNodeRec { node: 0x420D4E5Fu32, title_off: 46, id_off: 46, title_len: 0, id_len: 0, chapter: 1, flags: 4 },
    StoryNodeRec { node: 0x2E52C93Fu32, title_off: 72, id_off: 46, title_len: 13, id_len: 0, chapter: 1, flags: 4 },
    StoryNodeRec { node: 0x390EC5B1u32, title_off: 46, id_off: 46, title_len: 0, id_len: 0, chapter: 1, flags: 4 },
    StoryNodeRec { node: 0x0B8F732Bu32, title_off: 85, id_off: 46, title_len: 15, id_len: 0, chapter: 1, flags: 5 },
    StoryNodeRec { node: 0x1F918674u32, title_off: 100, id_off: 46, title_len: 14, id_len: 0, chapter: 1, flags: 6 },
    StoryNodeRec { node: 0xD4C46B13u32, title_off: 100, id_off: 46, title_len: 14, id_len: 0, chapter: 1, flags: 6 },
    StoryNodeRec { node: 0xAA6777D0u32, title_off: 114, id_off: 122, title_len: 8, id_len: 13, chapter: 1, flags: 2 },
    StoryNodeRec { node: 0x6D00A899u32, title_off: 46, id_off: 46, title_len: 0, id_len: 0, chapter: 1, flags: 6 },
    StoryNodeRec { node: 0x5C2DDF0Au32, title_off: 46, id_off: 135, title_len: 0, id_len: 13, chapter: 1, flags: 4 },
    StoryNodeRec { node: 0xBCDC8945u32, title_off: 46, id_off: 46, title_len: 0, id_len: 0, chapter: 1, flags: 3 },
    StoryNodeRec { node: 0x24291CCBu32, title_off: 46, id_off: 46, title_len: 0, id_len: 0, chapter: 1, flags: 3 },
    StoryNodeRec { node: 0x80117A7Fu32, title_off: 46, id_off: 46, title_len: 0, id_len: 0, chapter: 1, flags: 3 },
    StoryNodeRec { node: 0xA2C3E9CEu32, title_off: 46, id_off: 46, title_len: 19, id_len: 0, chapter: 1, flags: 4 },
    StoryNodeRec { node: 0x9D6E8379u32, title_off: 65, id_off: 46, title_len: 7, id_len: 0, chapter: 1, flags: 6 },
    StoryNodeRec { node: 0xF4297B22u32, title_off: 85, id_off: 46, title_len: 15, id_len: 0, chapter: 1, flags: 5 },
    StoryNodeRec { node: 0xD0BB271Eu32, title_off: 148, id_off: 46, title_len: 14, id_len: 0, chapter: 1, flags: 4 },
    StoryNodeRec { node: 0x5CC06D4Bu32, title_off: 85, id_off: 46, title_len: 15, id_len: 0, chapter: 1, flags: 5 },
    StoryNodeRec { node: 0x9966545Cu32, title_off: 85, id_off: 46, title_len: 15, id_len: 0, chapter: 1, flags: 5 },
    StoryNodeRec { node: 0x8E2C223Fu32, title_off: 85, id_off: 46, title_len: 15, id_len: 0, chapter: 1, flags: 5 },
    StoryNodeRec { node: 0xBE16EF50u32, title_off: 162, id_off: 180, title_len: 18, id_len: 14, chapter: 1, flags: 2 },
    StoryNodeRec { node: 0x3A0F4AB6u32, title_off: 194, id_off: 46, title_len: 8, id_len: 0, chapter: 1, flags: 2 },
    StoryNodeRec { node: 0x8D1D5CB9u32, title_off: 202, id_off: 213, title_len: 11, id_len: 13, chapter: 1, flags: 2 },
    StoryNodeRec { node: 0xCF59487Du32, title_off: 226, id_off: 239, title_len: 13, id_len: 13, chapter: 1, flags: 4 },
    StoryNodeRec { node: 0x435658D4u32, title_off: 252, id_off: 276, title_len: 24, id_len: 13, chapter: 1, flags: 4 },
    StoryNodeRec { node: 0x2BDCBCCFu32, title_off: 289, id_off: 298, title_len: 9, id_len: 12, chapter: 1, flags: 0 },
    StoryNodeRec { node: 0x3DBD93B8u32, title_off: 310, id_off: 46, title_len: 18, id_len: 0, chapter: 1, flags: 6 },
    StoryNodeRec { node: 0x491D8680u32, title_off: 328, id_off: 46, title_len: 18, id_len: 0, chapter: 1, flags: 3 },
    StoryNodeRec { node: 0xCCD62768u32, title_off: 346, id_off: 46, title_len: 8, id_len: 0, chapter: 1, flags: 6 },
    StoryNodeRec { node: 0x80685507u32, title_off: 354, id_off: 46, title_len: 17, id_len: 0, chapter: 1, flags: 6 },
    StoryNodeRec { node: 0xD04CA003u32, title_off: 371, id_off: 46, title_len: 17, id_len: 0, chapter: 1, flags: 6 },
    StoryNodeRec { node: 0x76020812u32, title_off: 388, id_off: 46, title_len: 11, id_len: 0, chapter: 1, flags: 1 },
    StoryNodeRec { node: 0x82F71C77u32, title_off: 388, id_off: 46, title_len: 11, id_len: 0, chapter: 1, flags: 0 },
    StoryNodeRec { node: 0x572D8934u32, title_off: 46, id_off: 46, title_len: 0, id_len: 0, chapter: 1, flags: 5 },
    StoryNodeRec { node: 0x01928BEEu32, title_off: 399, id_off: 46, title_len: 18, id_len: 0, chapter: 1, flags: 5 },
    StoryNodeRec { node: 0x9F49ABFBu32, title_off: 46, id_off: 46, title_len: 0, id_len: 0, chapter: 1, flags: 5 },
    StoryNodeRec { node: 0x6F22C05Du32, title_off: 46, id_off: 46, title_len: 0, id_len: 0, chapter: 1, flags: 5 },
    StoryNodeRec { node: 0x81774A5Au32, title_off: 46, id_off: 46, title_len: 0, id_len: 0, chapter: 1, flags: 5 },
    StoryNodeRec { node: 0x5C799F59u32, title_off: 46, id_off: 46, title_len: 0, id_len: 0, chapter: 1, flags: 5 },
    StoryNodeRec { node: 0xC981B3A2u32, title_off: 417, id_off: 46, title_len: 25, id_len: 0, chapter: 1, flags: 5 },
    StoryNodeRec { node: 0xB8997E7Bu32, title_off: 46, id_off: 46, title_len: 0, id_len: 0, chapter: 1, flags: 5 },
    StoryNodeRec { node: 0x0BD0775Au32, title_off: 46, id_off: 46, title_len: 0, id_len: 0, chapter: 1, flags: 5 },
    StoryNodeRec { node: 0x04EA5AB7u32, title_off: 399, id_off: 46, title_len: 18, id_len: 0, chapter: 1, flags: 5 },
    StoryNodeRec { node: 0x85B7DED5u32, title_off: 46, id_off: 46, title_len: 0, id_len: 0, chapter: 1, flags: 5 },
    StoryNodeRec { node: 0x01A90CF1u32, title_off: 442, id_off: 46, title_len: 18, id_len: 0, chapter: 1, flags: 5 },
    StoryNodeRec { node: 0xD67687FCu32, title_off: 442, id_off: 46, title_len: 18, id_len: 0, chapter: 1, flags: 5 },
    StoryNodeRec { node: 0xD9181F44u32, title_off: 442, id_off: 46, title_len: 18, id_len: 0, chapter: 1, flags: 5 },
    StoryNodeRec { node: 0xC0742DE7u32, title_off: 399, id_off: 460, title_len: 18, id_len: 9, chapter: 1, flags: 5 },
    StoryNodeRec { node: 0xBD0A420Bu32, title_off: 46, id_off: 46, title_len: 0, id_len: 0, chapter: 1, flags: 5 },
    StoryNodeRec { node: 0x9F7E7AD5u32, title_off: 399, id_off: 46, title_len: 18, id_len: 0, chapter: 1, flags: 5 },
    StoryNodeRec { node: 0xFCC153D8u32, title_off: 417, id_off: 46, title_len: 25, id_len: 0, chapter: 1, flags: 5 },
    StoryNodeRec { node: 0xD4D493BCu32, title_off: 399, id_off: 46, title_len: 18, id_len: 0, chapter: 1, flags: 5 },
    StoryNodeRec { node: 0xF113EA2Eu32, title_off: 399, id_off: 46, title_len: 18, id_len: 0, chapter: 1, flags: 5 },
    StoryNodeRec { node: 0x72D5EF60u32, title_off: 46, id_off: 46, title_len: 0, id_len: 0, chapter: 1, flags: 5 },
    StoryNodeRec { node: 0xAA31EBACu32, title_off: 469, id_off: 46, title_len: 25, id_len: 0, chapter: 1, flags: 5 },
    StoryNodeRec { node: 0x286E9662u32, title_off: 494, id_off: 501, title_len: 7, id_len: 8, chapter: 1, flags: 0 },
    StoryNodeRec { node: 0xB3D95257u32, title_off: 509, id_off: 525, title_len: 16, id_len: 13, chapter: 1, flags: 4 },
    StoryNodeRec { node: 0xB0A38666u32, title_off: 46, id_off: 46, title_len: 0, id_len: 0, chapter: 1, flags: 5 },
    StoryNodeRec { node: 0x3B1E5B12u32, title_off: 538, id_off: 547, title_len: 9, id_len: 10, chapter: 1, flags: 5 },
    StoryNodeRec { node: 0x85E346AFu32, title_off: 46, id_off: 46, title_len: 0, id_len: 0, chapter: 1, flags: 5 },
    StoryNodeRec { node: 0x018E507Bu32, title_off: 557, id_off: 46, title_len: 13, id_len: 0, chapter: 1, flags: 2 },
    StoryNodeRec { node: 0x5CABCFC1u32, title_off: 570, id_off: 46, title_len: 24, id_len: 0, chapter: 1, flags: 5 },
    StoryNodeRec { node: 0x7050A4E9u32, title_off: 594, id_off: 46, title_len: 25, id_len: 0, chapter: 1, flags: 5 },
    StoryNodeRec { node: 0x5E66F85Au32, title_off: 619, id_off: 46, title_len: 20, id_len: 0, chapter: 1, flags: 5 },
    StoryNodeRec { node: 0x423031CCu32, title_off: 639, id_off: 46, title_len: 18, id_len: 0, chapter: 1, flags: 5 },
    StoryNodeRec { node: 0xD88DF72Au32, title_off: 657, id_off: 46, title_len: 22, id_len: 0, chapter: 1, flags: 5 },
    StoryNodeRec { node: 0xE9AE2E0Bu32, title_off: 679, id_off: 46, title_len: 16, id_len: 0, chapter: 1, flags: 5 },
    StoryNodeRec { node: 0x2A4822B9u32, title_off: 695, id_off: 46, title_len: 22, id_len: 0, chapter: 1, flags: 5 },
    StoryNodeRec { node: 0x4AAAE4B5u32, title_off: 717, id_off: 46, title_len: 20, id_len: 0, chapter: 1, flags: 5 },
    StoryNodeRec { node: 0xA54D9AF2u32, title_off: 737, id_off: 46, title_len: 21, id_len: 0, chapter: 1, flags: 5 },
    StoryNodeRec { node: 0xEA7EAE22u32, title_off: 758, id_off: 769, title_len: 11, id_len: 9, chapter: 1, flags: 0 },
    StoryNodeRec { node: 0x9958F01Au32, title_off: 778, id_off: 793, title_len: 15, id_len: 13, chapter: 1, flags: 3 },
    StoryNodeRec { node: 0xCD5BE500u32, title_off: 806, id_off: 817, title_len: 11, id_len: 7, chapter: 1, flags: 0 },
    StoryNodeRec { node: 0x8A13EAEBu32, title_off: 824, id_off: 831, title_len: 7, id_len: 7, chapter: 1, flags: 0 },
    StoryNodeRec { node: 0xC0247E09u32, title_off: 838, id_off: 846, title_len: 8, id_len: 14, chapter: 1, flags: 2 },
    StoryNodeRec { node: 0x25012A4Du32, title_off: 860, id_off: 873, title_len: 13, id_len: 12, chapter: 1, flags: 0 },
    StoryNodeRec { node: 0x57992DCCu32, title_off: 885, id_off: 46, title_len: 12, id_len: 0, chapter: 1, flags: 0 },
    StoryNodeRec { node: 0xC86B8CD3u32, title_off: 885, id_off: 46, title_len: 12, id_len: 0, chapter: 1, flags: 0 },
    StoryNodeRec { node: 0x9FD70CADu32, title_off: 897, id_off: 912, title_len: 15, id_len: 9, chapter: 1, flags: 1 },
    StoryNodeRec { node: 0x553AED00u32, title_off: 921, id_off: 935, title_len: 14, id_len: 9, chapter: 1, flags: 1 },
    StoryNodeRec { node: 0xA03CE927u32, title_off: 944, id_off: 962, title_len: 18, id_len: 8, chapter: 2, flags: 1 },
    StoryNodeRec { node: 0xC6BB4257u32, title_off: 46, id_off: 46, title_len: 0, id_len: 0, chapter: 2, flags: 6 },
    StoryNodeRec { node: 0x9B64B0C9u32, title_off: 46, id_off: 46, title_len: 0, id_len: 0, chapter: 2, flags: 6 },
    StoryNodeRec { node: 0x6F40F559u32, title_off: 46, id_off: 46, title_len: 0, id_len: 0, chapter: 2, flags: 6 },
    StoryNodeRec { node: 0xD1A409AFu32, title_off: 46, id_off: 46, title_len: 0, id_len: 0, chapter: 2, flags: 6 },
    StoryNodeRec { node: 0x65BFF777u32, title_off: 970, id_off: 46, title_len: 17, id_len: 0, chapter: 2, flags: 3 },
    StoryNodeRec { node: 0x8B4CA7DEu32, title_off: 970, id_off: 46, title_len: 17, id_len: 0, chapter: 2, flags: 3 },
    StoryNodeRec { node: 0x2ED28E2Cu32, title_off: 987, id_off: 46, title_len: 13, id_len: 0, chapter: 2, flags: 6 },
    StoryNodeRec { node: 0x4D0DD718u32, title_off: 1000, id_off: 1016, title_len: 16, id_len: 9, chapter: 2, flags: 0 },
    StoryNodeRec { node: 0x33EE17F7u32, title_off: 1025, id_off: 1036, title_len: 11, id_len: 9, chapter: 2, flags: 0 },
    StoryNodeRec { node: 0x898411BCu32, title_off: 1045, id_off: 46, title_len: 10, id_len: 0, chapter: 2, flags: 0 },
    StoryNodeRec { node: 0x8C9868E8u32, title_off: 1045, id_off: 46, title_len: 10, id_len: 0, chapter: 2, flags: 0 },
    StoryNodeRec { node: 0xE825169Cu32, title_off: 46, id_off: 46, title_len: 0, id_len: 0, chapter: 2, flags: 0 },
    StoryNodeRec { node: 0x2485051Du32, title_off: 1055, id_off: 1064, title_len: 9, id_len: 8, chapter: 2, flags: 0 },
    StoryNodeRec { node: 0x5B56FAC9u32, title_off: 1072, id_off: 46, title_len: 18, id_len: 0, chapter: 2, flags: 6 },
    StoryNodeRec { node: 0xC32DF869u32, title_off: 1072, id_off: 46, title_len: 18, id_len: 0, chapter: 2, flags: 6 },
    StoryNodeRec { node: 0x0EA3EE18u32, title_off: 1072, id_off: 46, title_len: 18, id_len: 0, chapter: 2, flags: 6 },
    StoryNodeRec { node: 0x2292A831u32, title_off: 1072, id_off: 46, title_len: 18, id_len: 0, chapter: 2, flags: 6 },
    StoryNodeRec { node: 0x2C0933CEu32, title_off: 1090, id_off: 1103, title_len: 13, id_len: 8, chapter: 2, flags: 0 },
    StoryNodeRec { node: 0xA0E1218Eu32, title_off: 1111, id_off: 1123, title_len: 12, id_len: 12, chapter: 2, flags: 1 },
    StoryNodeRec { node: 0xE329558Eu32, title_off: 46, id_off: 46, title_len: 0, id_len: 0, chapter: 2, flags: 5 },
    StoryNodeRec { node: 0x03BCA411u32, title_off: 46, id_off: 46, title_len: 0, id_len: 0, chapter: 2, flags: 4 },
    StoryNodeRec { node: 0xA99F1F88u32, title_off: 1135, id_off: 46, title_len: 11, id_len: 0, chapter: 2, flags: 4 },
    StoryNodeRec { node: 0x55527DFAu32, title_off: 46, id_off: 46, title_len: 0, id_len: 0, chapter: 2, flags: 5 },
    StoryNodeRec { node: 0xBC294FC0u32, title_off: 1146, id_off: 46, title_len: 14, id_len: 0, chapter: 2, flags: 5 },
    StoryNodeRec { node: 0xA2B2F7F5u32, title_off: 1160, id_off: 46, title_len: 11, id_len: 0, chapter: 2, flags: 4 },
    StoryNodeRec { node: 0x34FB193Bu32, title_off: 1171, id_off: 46, title_len: 28, id_len: 0, chapter: 2, flags: 5 },
    StoryNodeRec { node: 0x577749AFu32, title_off: 1199, id_off: 1223, title_len: 24, id_len: 10, chapter: 2, flags: 5 },
    StoryNodeRec { node: 0xCDCA69F0u32, title_off: 1233, id_off: 1246, title_len: 13, id_len: 7, chapter: 2, flags: 0 },
    StoryNodeRec { node: 0x66672A36u32, title_off: 1253, id_off: 46, title_len: 14, id_len: 0, chapter: 2, flags: 5 },
    StoryNodeRec { node: 0x0F9674A9u32, title_off: 1160, id_off: 46, title_len: 11, id_len: 0, chapter: 2, flags: 4 },
    StoryNodeRec { node: 0x5816F4A6u32, title_off: 1135, id_off: 46, title_len: 11, id_len: 0, chapter: 2, flags: 4 },
    StoryNodeRec { node: 0xE6C723EBu32, title_off: 1135, id_off: 46, title_len: 11, id_len: 0, chapter: 2, flags: 4 },
    StoryNodeRec { node: 0xA82AAEF8u32, title_off: 1135, id_off: 46, title_len: 11, id_len: 0, chapter: 2, flags: 4 },
    StoryNodeRec { node: 0xC90CB045u32, title_off: 1160, id_off: 46, title_len: 11, id_len: 0, chapter: 2, flags: 4 },
    StoryNodeRec { node: 0x73087E8Fu32, title_off: 1267, id_off: 1285, title_len: 18, id_len: 13, chapter: 2, flags: 4 },
    StoryNodeRec { node: 0x8B6D9DB7u32, title_off: 1298, id_off: 46, title_len: 28, id_len: 0, chapter: 2, flags: 6 },
    StoryNodeRec { node: 0xAB2090A3u32, title_off: 1326, id_off: 1350, title_len: 24, id_len: 12, chapter: 2, flags: 4 },
    StoryNodeRec { node: 0xC10AE38Au32, title_off: 1362, id_off: 46, title_len: 24, id_len: 0, chapter: 2, flags: 5 },
    StoryNodeRec { node: 0xA038AC1Du32, title_off: 1386, id_off: 46, title_len: 19, id_len: 0, chapter: 2, flags: 5 },
    StoryNodeRec { node: 0xAB30BA86u32, title_off: 1405, id_off: 46, title_len: 20, id_len: 0, chapter: 2, flags: 5 },
    StoryNodeRec { node: 0x51B9CEB4u32, title_off: 1425, id_off: 46, title_len: 17, id_len: 0, chapter: 2, flags: 5 },
    StoryNodeRec { node: 0xBC739A75u32, title_off: 1442, id_off: 46, title_len: 19, id_len: 0, chapter: 2, flags: 5 },
    StoryNodeRec { node: 0x3580E071u32, title_off: 1461, id_off: 46, title_len: 16, id_len: 0, chapter: 2, flags: 5 },
    StoryNodeRec { node: 0xAF9FDBBEu32, title_off: 1477, id_off: 1494, title_len: 17, id_len: 8, chapter: 2, flags: 0 },
    StoryNodeRec { node: 0x54204C4Du32, title_off: 1502, id_off: 46, title_len: 12, id_len: 0, chapter: 2, flags: 0 },
    StoryNodeRec { node: 0xCFF805D4u32, title_off: 1502, id_off: 46, title_len: 12, id_len: 0, chapter: 2, flags: 0 },
    StoryNodeRec { node: 0xED45730Fu32, title_off: 1514, id_off: 1534, title_len: 20, id_len: 8, chapter: 2, flags: 1 },
    StoryNodeRec { node: 0xB928CB97u32, title_off: 1542, id_off: 46, title_len: 30, id_len: 0, chapter: 3, flags: 6 },
    StoryNodeRec { node: 0x40023181u32, title_off: 1572, id_off: 46, title_len: 20, id_len: 0, chapter: 3, flags: 4 },
    StoryNodeRec { node: 0x5B4288FAu32, title_off: 1592, id_off: 46, title_len: 13, id_len: 0, chapter: 3, flags: 4 },
    StoryNodeRec { node: 0x9E85318Eu32, title_off: 1592, id_off: 46, title_len: 13, id_len: 0, chapter: 3, flags: 4 },
    StoryNodeRec { node: 0xB2150F00u32, title_off: 1605, id_off: 1620, title_len: 15, id_len: 8, chapter: 3, flags: 0 },
    StoryNodeRec { node: 0x767AF876u32, title_off: 46, id_off: 46, title_len: 0, id_len: 0, chapter: 3, flags: 5 },
    StoryNodeRec { node: 0x4A8A2D73u32, title_off: 46, id_off: 46, title_len: 0, id_len: 0, chapter: 3, flags: 5 },
    StoryNodeRec { node: 0xD4A3EF99u32, title_off: 46, id_off: 46, title_len: 0, id_len: 0, chapter: 3, flags: 5 },
    StoryNodeRec { node: 0xF1306EC9u32, title_off: 46, id_off: 46, title_len: 0, id_len: 0, chapter: 3, flags: 5 },
    StoryNodeRec { node: 0x64E2D10Eu32, title_off: 1628, id_off: 46, title_len: 16, id_len: 0, chapter: 3, flags: 5 },
    StoryNodeRec { node: 0x6ABA5177u32, title_off: 46, id_off: 46, title_len: 0, id_len: 0, chapter: 3, flags: 5 },
    StoryNodeRec { node: 0x9D391944u32, title_off: 46, id_off: 46, title_len: 0, id_len: 0, chapter: 3, flags: 5 },
    StoryNodeRec { node: 0xB4C0596Eu32, title_off: 46, id_off: 46, title_len: 0, id_len: 0, chapter: 3, flags: 5 },
    StoryNodeRec { node: 0x6B46D728u32, title_off: 46, id_off: 46, title_len: 0, id_len: 0, chapter: 3, flags: 5 },
    StoryNodeRec { node: 0x24069D6Fu32, title_off: 1644, id_off: 46, title_len: 30, id_len: 0, chapter: 3, flags: 4 },
    StoryNodeRec { node: 0x04D74313u32, title_off: 1628, id_off: 46, title_len: 16, id_len: 0, chapter: 3, flags: 5 },
    StoryNodeRec { node: 0xBF972A57u32, title_off: 1644, id_off: 46, title_len: 30, id_len: 0, chapter: 3, flags: 4 },
    StoryNodeRec { node: 0x7D0D6AAEu32, title_off: 1674, id_off: 46, title_len: 25, id_len: 0, chapter: 3, flags: 4 },
    StoryNodeRec { node: 0x9CE73934u32, title_off: 1699, id_off: 46, title_len: 21, id_len: 0, chapter: 3, flags: 4 },
    StoryNodeRec { node: 0x353F29E8u32, title_off: 1720, id_off: 1736, title_len: 16, id_len: 13, chapter: 3, flags: 4 },
    StoryNodeRec { node: 0x85CECCC6u32, title_off: 1749, id_off: 1761, title_len: 12, id_len: 13, chapter: 3, flags: 4 },
    StoryNodeRec { node: 0x1654C7A8u32, title_off: 1774, id_off: 46, title_len: 18, id_len: 0, chapter: 3, flags: 0 },
    StoryNodeRec { node: 0xACFD0B83u32, title_off: 1774, id_off: 46, title_len: 18, id_len: 0, chapter: 3, flags: 1 },
    StoryNodeRec { node: 0x7F06C74Cu32, title_off: 1774, id_off: 46, title_len: 18, id_len: 0, chapter: 3, flags: 0 },
    StoryNodeRec { node: 0x9A2D377Cu32, title_off: 1774, id_off: 46, title_len: 18, id_len: 0, chapter: 3, flags: 0 },
    StoryNodeRec { node: 0x18F3B1E4u32, title_off: 1774, id_off: 1792, title_len: 18, id_len: 8, chapter: 3, flags: 0 },
    StoryNodeRec { node: 0x79A9F8C7u32, title_off: 1774, id_off: 1800, title_len: 18, id_len: 8, chapter: 3, flags: 1 },
    StoryNodeRec { node: 0xC0EEA94Fu32, title_off: 1808, id_off: 46, title_len: 22, id_len: 0, chapter: 3, flags: 6 },
    StoryNodeRec { node: 0xDDE63EAEu32, title_off: 1774, id_off: 1830, title_len: 18, id_len: 9, chapter: 3, flags: 0 },
    StoryNodeRec { node: 0x6BECA975u32, title_off: 1839, id_off: 1854, title_len: 15, id_len: 12, chapter: 3, flags: 4 },
    StoryNodeRec { node: 0x3F7D2082u32, title_off: 1866, id_off: 1877, title_len: 11, id_len: 13, chapter: 3, flags: 2 },
    StoryNodeRec { node: 0xD0D962A8u32, title_off: 1890, id_off: 1896, title_len: 6, id_len: 13, chapter: 3, flags: 3 },
    StoryNodeRec { node: 0x2AEA11A4u32, title_off: 1909, id_off: 1924, title_len: 15, id_len: 7, chapter: 3, flags: 0 },
    StoryNodeRec { node: 0x2E9AD343u32, title_off: 1931, id_off: 46, title_len: 25, id_len: 0, chapter: 3, flags: 4 },
    StoryNodeRec { node: 0x9006DDC1u32, title_off: 1931, id_off: 46, title_len: 25, id_len: 0, chapter: 3, flags: 4 },
    StoryNodeRec { node: 0x1E937D02u32, title_off: 1931, id_off: 46, title_len: 25, id_len: 0, chapter: 3, flags: 4 },
    StoryNodeRec { node: 0xFD33344Du32, title_off: 1956, id_off: 1973, title_len: 17, id_len: 13, chapter: 3, flags: 4 },
    StoryNodeRec { node: 0x02D89377u32, title_off: 1931, id_off: 46, title_len: 25, id_len: 0, chapter: 3, flags: 4 },
    StoryNodeRec { node: 0xCCCDF502u32, title_off: 1931, id_off: 46, title_len: 25, id_len: 0, chapter: 3, flags: 4 },
    StoryNodeRec { node: 0xFE30D3AAu32, title_off: 1931, id_off: 46, title_len: 25, id_len: 0, chapter: 3, flags: 4 },
    StoryNodeRec { node: 0x3F16B037u32, title_off: 1986, id_off: 1992, title_len: 6, id_len: 13, chapter: 3, flags: 4 },
    StoryNodeRec { node: 0x8A571D20u32, title_off: 2005, id_off: 46, title_len: 14, id_len: 0, chapter: 3, flags: 4 },
    StoryNodeRec { node: 0xB97E0D5Fu32, title_off: 2019, id_off: 2033, title_len: 14, id_len: 12, chapter: 3, flags: 4 },
    StoryNodeRec { node: 0xDC43C745u32, title_off: 2045, id_off: 46, title_len: 17, id_len: 0, chapter: 3, flags: 3 },
    StoryNodeRec { node: 0x2A54BD24u32, title_off: 2062, id_off: 46, title_len: 11, id_len: 0, chapter: 3, flags: 2 },
    StoryNodeRec { node: 0x93812CA8u32, title_off: 2073, id_off: 46, title_len: 32, id_len: 0, chapter: 3, flags: 6 },
    StoryNodeRec { node: 0x10BB0C98u32, title_off: 2105, id_off: 2122, title_len: 17, id_len: 9, chapter: 3, flags: 0 },
    StoryNodeRec { node: 0xB093FCCDu32, title_off: 46, id_off: 46, title_len: 0, id_len: 0, chapter: 3, flags: 6 },
    StoryNodeRec { node: 0x180036EAu32, title_off: 2131, id_off: 2142, title_len: 11, id_len: 9, chapter: 3, flags: 0 },
    StoryNodeRec { node: 0x6DA1950Fu32, title_off: 2151, id_off: 46, title_len: 17, id_len: 0, chapter: 3, flags: 0 },
    StoryNodeRec { node: 0xC3253109u32, title_off: 2151, id_off: 46, title_len: 17, id_len: 0, chapter: 3, flags: 0 },
    StoryNodeRec { node: 0x85AD5E13u32, title_off: 2168, id_off: 2180, title_len: 12, id_len: 8, chapter: 3, flags: 0 },
    StoryNodeRec { node: 0x3778FCBEu32, title_off: 2188, id_off: 2197, title_len: 9, id_len: 12, chapter: 3, flags: 4 },
    StoryNodeRec { node: 0xC9C24DE2u32, title_off: 2209, id_off: 2220, title_len: 11, id_len: 12, chapter: 3, flags: 5 },
    StoryNodeRec { node: 0x48AEC03Au32, title_off: 2232, id_off: 2247, title_len: 15, id_len: 13, chapter: 3, flags: 4 },
    StoryNodeRec { node: 0x6E99A861u32, title_off: 2260, id_off: 2275, title_len: 15, id_len: 7, chapter: 3, flags: 0 },
    StoryNodeRec { node: 0x3CF5D21Bu32, title_off: 2282, id_off: 2293, title_len: 11, id_len: 9, chapter: 3, flags: 0 },
    StoryNodeRec { node: 0xC7C740D8u32, title_off: 2302, id_off: 2327, title_len: 25, id_len: 9, chapter: 3, flags: 0 },
    StoryNodeRec { node: 0xFA81A355u32, title_off: 2336, id_off: 2351, title_len: 15, id_len: 9, chapter: 3, flags: 1 },
    StoryNodeRec { node: 0x8E675A9Fu32, title_off: 2360, id_off: 2376, title_len: 16, id_len: 9, chapter: 3, flags: 0 },
    StoryNodeRec { node: 0x8A7DD197u32, title_off: 2385, id_off: 2394, title_len: 9, id_len: 8, chapter: 3, flags: 0 },
    StoryNodeRec { node: 0x3C2471D2u32, title_off: 46, id_off: 46, title_len: 0, id_len: 0, chapter: 3, flags: 6 },
    StoryNodeRec { node: 0x685239C0u32, title_off: 2402, id_off: 2418, title_len: 16, id_len: 9, chapter: 3, flags: 0 },
    StoryNodeRec { node: 0x1541778Fu32, title_off: 2427, id_off: 2434, title_len: 7, id_len: 9, chapter: 3, flags: 0 },
    StoryNodeRec { node: 0xC8DC351Cu32, title_off: 2443, id_off: 46, title_len: 14, id_len: 0, chapter: 3, flags: 5 },
    StoryNodeRec { node: 0xA3D087E0u32, title_off: 2457, id_off: 46, title_len: 29, id_len: 0, chapter: 3, flags: 3 },
    StoryNodeRec { node: 0x4AAD5602u32, title_off: 2486, id_off: 46, title_len: 29, id_len: 0, chapter: 3, flags: 3 },
    StoryNodeRec { node: 0x3F58776Fu32, title_off: 46, id_off: 46, title_len: 0, id_len: 0, chapter: 3, flags: 3 },
    StoryNodeRec { node: 0x0EFCBAEFu32, title_off: 2515, id_off: 46, title_len: 27, id_len: 0, chapter: 3, flags: 3 },
    StoryNodeRec { node: 0x1C44A526u32, title_off: 2542, id_off: 2567, title_len: 25, id_len: 13, chapter: 3, flags: 4 },
    StoryNodeRec { node: 0x85EB6AB9u32, title_off: 2580, id_off: 2594, title_len: 14, id_len: 9, chapter: 3, flags: 0 },
    StoryNodeRec { node: 0xAAAC9F8Au32, title_off: 2603, id_off: 2613, title_len: 10, id_len: 9, chapter: 3, flags: 0 },
    StoryNodeRec { node: 0xB90DD244u32, title_off: 2622, id_off: 2638, title_len: 16, id_len: 9, chapter: 3, flags: 0 },
    StoryNodeRec { node: 0xE095F276u32, title_off: 2647, id_off: 46, title_len: 11, id_len: 0, chapter: 3, flags: 1 },
    StoryNodeRec { node: 0x14145070u32, title_off: 2647, id_off: 2658, title_len: 11, id_len: 9, chapter: 3, flags: 0 },
    StoryNodeRec { node: 0xF43E37C2u32, title_off: 2667, id_off: 2679, title_len: 12, id_len: 8, chapter: 4, flags: 1 },
    StoryNodeRec { node: 0x9737FFD0u32, title_off: 46, id_off: 46, title_len: 0, id_len: 0, chapter: 4, flags: 5 },
    StoryNodeRec { node: 0xD57E1F9Au32, title_off: 2687, id_off: 46, title_len: 14, id_len: 0, chapter: 4, flags: 5 },
    StoryNodeRec { node: 0xA1B3E551u32, title_off: 46, id_off: 46, title_len: 0, id_len: 0, chapter: 4, flags: 5 },
    StoryNodeRec { node: 0x3515AEE3u32, title_off: 2701, id_off: 2710, title_len: 9, id_len: 12, chapter: 4, flags: 4 },
    StoryNodeRec { node: 0x9545B768u32, title_off: 2722, id_off: 2735, title_len: 13, id_len: 8, chapter: 4, flags: 0 },
    StoryNodeRec { node: 0x92B06BCDu32, title_off: 2743, id_off: 46, title_len: 11, id_len: 0, chapter: 4, flags: 2 },
    StoryNodeRec { node: 0xE762D7FAu32, title_off: 2754, id_off: 46, title_len: 12, id_len: 0, chapter: 4, flags: 6 },
    StoryNodeRec { node: 0x5B2FAC83u32, title_off: 2766, id_off: 2778, title_len: 12, id_len: 7, chapter: 4, flags: 0 },
    StoryNodeRec { node: 0xA898E844u32, title_off: 2785, id_off: 2795, title_len: 10, id_len: 9, chapter: 4, flags: 0 },
    StoryNodeRec { node: 0xD897FCC6u32, title_off: 2804, id_off: 2815, title_len: 11, id_len: 8, chapter: 4, flags: 0 },
    StoryNodeRec { node: 0xFDB3F3ECu32, title_off: 46, id_off: 46, title_len: 0, id_len: 0, chapter: 4, flags: 1 },
    StoryNodeRec { node: 0x1EC7958Du32, title_off: 2823, id_off: 2835, title_len: 12, id_len: 16, chapter: 4, flags: 2 },
    StoryNodeRec { node: 0x556D6294u32, title_off: 2851, id_off: 46, title_len: 15, id_len: 0, chapter: 4, flags: 6 },
    StoryNodeRec { node: 0xDCF93FD1u32, title_off: 46, id_off: 46, title_len: 0, id_len: 0, chapter: 4, flags: 6 },
    StoryNodeRec { node: 0xF4E396F2u32, title_off: 2866, id_off: 2878, title_len: 12, id_len: 9, chapter: 4, flags: 0 },
    StoryNodeRec { node: 0x8B6C9445u32, title_off: 2887, id_off: 46, title_len: 20, id_len: 0, chapter: 4, flags: 6 },
    StoryNodeRec { node: 0x86241177u32, title_off: 2907, id_off: 2927, title_len: 20, id_len: 12, chapter: 4, flags: 3 },
    StoryNodeRec { node: 0xC4006BEDu32, title_off: 2939, id_off: 2947, title_len: 8, id_len: 9, chapter: 4, flags: 0 },
    StoryNodeRec { node: 0x20AEA9DCu32, title_off: 2956, id_off: 2972, title_len: 16, id_len: 9, chapter: 4, flags: 0 },
    StoryNodeRec { node: 0xF6CC073Bu32, title_off: 2981, id_off: 3006, title_len: 25, id_len: 9, chapter: 4, flags: 0 },
    StoryNodeRec { node: 0x6F6B1A5Du32, title_off: 3015, id_off: 46, title_len: 12, id_len: 0, chapter: 4, flags: 0 },
    StoryNodeRec { node: 0x877CB7ACu32, title_off: 3027, id_off: 3039, title_len: 12, id_len: 7, chapter: 4, flags: 0 },
    StoryNodeRec { node: 0xAFDA6AF7u32, title_off: 3046, id_off: 3061, title_len: 15, id_len: 9, chapter: 4, flags: 0 },
    StoryNodeRec { node: 0xE6700EEAu32, title_off: 3070, id_off: 3084, title_len: 14, id_len: 7, chapter: 4, flags: 0 },
    StoryNodeRec { node: 0xA6757BD6u32, title_off: 3091, id_off: 3101, title_len: 10, id_len: 8, chapter: 4, flags: 0 },
    StoryNodeRec { node: 0x7D77DE74u32, title_off: 3015, id_off: 3109, title_len: 12, id_len: 9, chapter: 4, flags: 0 },
    StoryNodeRec { node: 0x53771CA4u32, title_off: 3015, id_off: 3109, title_len: 12, id_len: 9, chapter: 4, flags: 0 },
    StoryNodeRec { node: 0xBAC3B1A5u32, title_off: 3118, id_off: 3128, title_len: 10, id_len: 9, chapter: 4, flags: 0 },
    StoryNodeRec { node: 0x1FDF224Fu32, title_off: 3137, id_off: 3155, title_len: 18, id_len: 9, chapter: 4, flags: 0 },
    StoryNodeRec { node: 0x427A4991u32, title_off: 3164, id_off: 3179, title_len: 15, id_len: 8, chapter: 4, flags: 0 },
    StoryNodeRec { node: 0x23DCA5C3u32, title_off: 3187, id_off: 3200, title_len: 13, id_len: 9, chapter: 4, flags: 0 },
    StoryNodeRec { node: 0xD9573744u32, title_off: 3209, id_off: 46, title_len: 13, id_len: 0, chapter: 4, flags: 0 },
    StoryNodeRec { node: 0x8DBD397Bu32, title_off: 3209, id_off: 46, title_len: 13, id_len: 0, chapter: 4, flags: 0 },
    StoryNodeRec { node: 0xBF3459D5u32, title_off: 3209, id_off: 46, title_len: 13, id_len: 0, chapter: 4, flags: 0 },
    StoryNodeRec { node: 0xE187592Cu32, title_off: 3222, id_off: 3232, title_len: 10, id_len: 9, chapter: 4, flags: 0 },
    StoryNodeRec { node: 0x10FFCE8Du32, title_off: 3241, id_off: 46, title_len: 13, id_len: 0, chapter: 4, flags: 0 },
    StoryNodeRec { node: 0xD734A81Du32, title_off: 3241, id_off: 46, title_len: 13, id_len: 0, chapter: 4, flags: 0 },
    StoryNodeRec { node: 0x905FCFFCu32, title_off: 3254, id_off: 3260, title_len: 6, id_len: 9, chapter: 4, flags: 0 },
    StoryNodeRec { node: 0xD56CD134u32, title_off: 3269, id_off: 3287, title_len: 18, id_len: 9, chapter: 4, flags: 1 },
    StoryNodeRec { node: 0x5D9F71F5u32, title_off: 3296, id_off: 3312, title_len: 16, id_len: 9, chapter: 5, flags: 1 },
    StoryNodeRec { node: 0x12D68F90u32, title_off: 3321, id_off: 3337, title_len: 16, id_len: 8, chapter: 5, flags: 1 },
    StoryNodeRec { node: 0xD737BF42u32, title_off: 3345, id_off: 3352, title_len: 7, id_len: 8, chapter: 5, flags: 0 },
    StoryNodeRec { node: 0x531D79BBu32, title_off: 3360, id_off: 3370, title_len: 10, id_len: 7, chapter: 5, flags: 0 },
    StoryNodeRec { node: 0x2D95FB88u32, title_off: 3377, id_off: 3399, title_len: 22, id_len: 8, chapter: 5, flags: 1 },
    StoryNodeRec { node: 0x807C964Bu32, title_off: 3377, id_off: 3407, title_len: 22, id_len: 8, chapter: 5, flags: 1 },
    StoryNodeRec { node: 0x1E722157u32, title_off: 46, id_off: 46, title_len: 0, id_len: 0, chapter: 5, flags: 5 },
    StoryNodeRec { node: 0x81D9FD4Cu32, title_off: 46, id_off: 46, title_len: 0, id_len: 0, chapter: 5, flags: 5 },
    StoryNodeRec { node: 0xA03CAEC5u32, title_off: 3415, id_off: 3425, title_len: 10, id_len: 7, chapter: 5, flags: 0 },
    StoryNodeRec { node: 0xF729F426u32, title_off: 3432, id_off: 3450, title_len: 18, id_len: 9, chapter: 5, flags: 0 },
    StoryNodeRec { node: 0x35697AD2u32, title_off: 3459, id_off: 46, title_len: 19, id_len: 0, chapter: 5, flags: 1 },
    StoryNodeRec { node: 0x79791CD0u32, title_off: 3459, id_off: 46, title_len: 19, id_len: 0, chapter: 5, flags: 1 },
    StoryNodeRec { node: 0x0057BCB7u32, title_off: 3459, id_off: 46, title_len: 19, id_len: 0, chapter: 5, flags: 1 },
    StoryNodeRec { node: 0x5CBA76FAu32, title_off: 3459, id_off: 46, title_len: 19, id_len: 0, chapter: 5, flags: 1 },
    StoryNodeRec { node: 0x69F1DEC8u32, title_off: 3459, id_off: 46, title_len: 19, id_len: 0, chapter: 5, flags: 1 },
    StoryNodeRec { node: 0x90F3F919u32, title_off: 3459, id_off: 46, title_len: 19, id_len: 0, chapter: 5, flags: 1 },
    StoryNodeRec { node: 0x9897C896u32, title_off: 3459, id_off: 46, title_len: 19, id_len: 0, chapter: 5, flags: 1 },
];

pub static SCRIPT_STAGES: [ScriptStageRec; 105] = [
    ScriptStageRec { stage1_hash: 0x8CE5E98Fu32, script_off: 3478, name_off: 2981, script_len: 11, name_len: 25, tier: 1, flags: 3, warp_x: 658.5f32, warp_y: 359.7f32, warp_z: 4.7f32 },
    ScriptStageRec { stage1_hash: 0x13AD9691u32, script_off: 3489, name_off: 3027, script_len: 19, name_len: 12, tier: 1, flags: 1, warp_x: 0.0f32, warp_y: 0.0f32, warp_z: 0.0f32 },
    ScriptStageRec { stage1_hash: 0xDA8F5F53u32, script_off: 3508, name_off: 2667, script_len: 22, name_len: 12, tier: 1, flags: 1, warp_x: 0.0f32, warp_y: 0.0f32, warp_z: 0.0f32 },
    ScriptStageRec { stage1_hash: 0x113004F1u32, script_off: 3530, name_off: 1072, script_len: 16, name_len: 18, tier: 1, flags: 1, warp_x: 0.0f32, warp_y: 0.0f32, warp_z: 0.0f32 },
    ScriptStageRec { stage1_hash: 0x5FBE3853u32, script_off: 3546, name_off: 3296, script_len: 20, name_len: 16, tier: 1, flags: 1, warp_x: 0.0f32, warp_y: 0.0f32, warp_z: 0.0f32 },
    ScriptStageRec { stage1_hash: 0xA4DEC62Cu32, script_off: 3566, name_off: 2907, script_len: 18, name_len: 20, tier: 1, flags: 1, warp_x: 0.0f32, warp_y: 0.0f32, warp_z: 0.0f32 },
    ScriptStageRec { stage1_hash: 0x0F640E77u32, script_off: 3584, name_off: 1866, script_len: 10, name_len: 11, tier: 1, flags: 1, warp_x: 0.0f32, warp_y: 0.0f32, warp_z: 0.0f32 },
    ScriptStageRec { stage1_hash: 0xFC3B297Fu32, script_off: 3594, name_off: 1090, script_len: 12, name_len: 13, tier: 1, flags: 3, warp_x: -5366.9f32, warp_y: 3480.4f32, warp_z: 66.8f32 },
    ScriptStageRec { stage1_hash: 0xA65B8A61u32, script_off: 3606, name_off: 2603, script_len: 14, name_len: 10, tier: 1, flags: 1, warp_x: 0.0f32, warp_y: 0.0f32, warp_z: 0.0f32 },
    ScriptStageRec { stage1_hash: 0xC931F0B2u32, script_off: 3620, name_off: 494, script_len: 16, name_len: 7, tier: 0, flags: 3, warp_x: -2689.2f32, warp_y: -6149.8f32, warp_z: 4.8f32 },
    ScriptStageRec { stage1_hash: 0x5FB89049u32, script_off: 3636, name_off: 778, script_len: 26, name_len: 15, tier: 1, flags: 3, warp_x: -2350.1f32, warp_y: -5535.9f32, warp_z: 6.0f32 },
    ScriptStageRec { stage1_hash: 0xBC91D1CBu32, script_off: 3662, name_off: 2062, script_len: 23, name_len: 11, tier: 3, flags: 1, warp_x: 0.0f32, warp_y: 0.0f32, warp_z: 0.0f32 },
    ScriptStageRec { stage1_hash: 0x583CA151u32, script_off: 3685, name_off: 3046, script_len: 21, name_len: 15, tier: 1, flags: 1, warp_x: 0.0f32, warp_y: 0.0f32, warp_z: 0.0f32 },
    ScriptStageRec { stage1_hash: 0x5B0D6BE0u32, script_off: 3706, name_off: 2260, script_len: 14, name_len: 15, tier: 1, flags: 1, warp_x: 0.0f32, warp_y: 0.0f32, warp_z: 0.0f32 },
    ScriptStageRec { stage1_hash: 0x6B65EB07u32, script_off: 3720, name_off: 1502, script_len: 16, name_len: 12, tier: 1, flags: 1, warp_x: 0.0f32, warp_y: 0.0f32, warp_z: 0.0f32 },
    ScriptStageRec { stage1_hash: 0x345B1EE5u32, script_off: 3736, name_off: 3015, script_len: 11, name_len: 12, tier: 1, flags: 3, warp_x: -476.2f32, warp_y: -294.4f32, warp_z: 4.0f32 },
    ScriptStageRec { stage1_hash: 0x00000000u32, script_off: 3747, name_off: 3764, script_len: 17, name_len: 21, tier: 3, flags: 0, warp_x: 0.0f32, warp_y: 0.0f32, warp_z: 0.0f32 },
    ScriptStageRec { stage1_hash: 0x3422ABAEu32, script_off: 3785, name_off: 758, script_len: 18, name_len: 11, tier: 4, flags: 1, warp_x: 0.0f32, warp_y: 0.0f32, warp_z: 0.0f32 },
    ScriptStageRec { stage1_hash: 0x8557B271u32, script_off: 3803, name_off: 3137, script_len: 17, name_len: 18, tier: 1, flags: 1, warp_x: 0.0f32, warp_y: 0.0f32, warp_z: 0.0f32 },
    ScriptStageRec { stage1_hash: 0x6B65EB07u32, script_off: 3820, name_off: 1111, script_len: 27, name_len: 12, tier: 1, flags: 1, warp_x: 0.0f32, warp_y: 0.0f32, warp_z: 0.0f32 },
    ScriptStageRec { stage1_hash: 0x33824F3Bu32, script_off: 3847, name_off: 388, script_len: 11, name_len: 11, tier: 4, flags: 3, warp_x: -2692.4f32, warp_y: -2952.0f32, warp_z: 12.4f32 },
    ScriptStageRec { stage1_hash: 0x288DA332u32, script_off: 3858, name_off: 2766, script_len: 12, name_len: 12, tier: 0, flags: 3, warp_x: 1953.4f32, warp_y: 1573.6f32, warp_z: 4.5f32 },
    ScriptStageRec { stage1_hash: 0x16B33AA7u32, script_off: 3870, name_off: 2360, script_len: 30, name_len: 16, tier: 1, flags: 1, warp_x: 0.0f32, warp_y: 0.0f32, warp_z: 0.0f32 },
    ScriptStageRec { stage1_hash: 0x00B2DF18u32, script_off: 3900, name_off: 2427, script_len: 9, name_len: 7, tier: 1, flags: 1, warp_x: 0.0f32, warp_y: 0.0f32, warp_z: 0.0f32 },
    ScriptStageRec { stage1_hash: 0x527EB29Cu32, script_off: 3909, name_off: 2168, script_len: 12, name_len: 12, tier: 0, flags: 3, warp_x: -359.3f32, warp_y: 1693.6f32, warp_z: 3.3f32 },
    ScriptStageRec { stage1_hash: 0x244D0579u32, script_off: 3921, name_off: 2151, script_len: 15, name_len: 17, tier: 1, flags: 1, warp_x: 0.0f32, warp_y: 0.0f32, warp_z: 0.0f32 },
    ScriptStageRec { stage1_hash: 0x87596796u32, script_off: 3936, name_off: 806, script_len: 14, name_len: 11, tier: 0, flags: 3, warp_x: -2246.8f32, warp_y: -5273.6f32, warp_z: 4.0f32 },
    ScriptStageRec { stage1_hash: 0x34A583C8u32, script_off: 3950, name_off: 1605, script_len: 8, name_len: 15, tier: 1, flags: 1, warp_x: 0.0f32, warp_y: 0.0f32, warp_z: 0.0f32 },
    ScriptStageRec { stage1_hash: 0x69F864B4u32, script_off: 3958, name_off: 2823, script_len: 25, name_len: 12, tier: 1, flags: 1, warp_x: 0.0f32, warp_y: 0.0f32, warp_z: 0.0f32 },
    ScriptStageRec { stage1_hash: 0xD20F0F33u32, script_off: 3983, name_off: 3164, script_len: 20, name_len: 15, tier: 1, flags: 1, warp_x: 0.0f32, warp_y: 0.0f32, warp_z: 0.0f32 },
    ScriptStageRec { stage1_hash: 0x8763E801u32, script_off: 4003, name_off: 3091, script_len: 27, name_len: 10, tier: 1, flags: 1, warp_x: 0.0f32, warp_y: 0.0f32, warp_z: 0.0f32 },
    ScriptStageRec { stage1_hash: 0x03F19065u32, script_off: 4030, name_off: 921, script_len: 27, name_len: 14, tier: 0, flags: 1, warp_x: 0.0f32, warp_y: 0.0f32, warp_z: 0.0f32 },
    ScriptStageRec { stage1_hash: 0x1D38B98Fu32, script_off: 4057, name_off: 3360, script_len: 20, name_len: 10, tier: 1, flags: 1, warp_x: 0.0f32, warp_y: 0.0f32, warp_z: 0.0f32 },
    ScriptStageRec { stage1_hash: 0x002BBF65u32, script_off: 4077, name_off: 838, script_len: 15, name_len: 8, tier: 0, flags: 1, warp_x: 0.0f32, warp_y: 0.0f32, warp_z: 0.0f32 },
    ScriptStageRec { stage1_hash: 0x64780A5Cu32, script_off: 4092, name_off: 557, script_len: 23, name_len: 13, tier: 3, flags: 3, warp_x: -2547.6f32, warp_y: -5863.2f32, warp_z: 5.7f32 },
    ScriptStageRec { stage1_hash: 0x5B8515CFu32, script_off: 4115, name_off: 4127, script_len: 12, name_len: 26, tier: 1, flags: 1, warp_x: 0.0f32, warp_y: 0.0f32, warp_z: 0.0f32 },
    ScriptStageRec { stage1_hash: 0x00000000u32, script_off: 4153, name_off: 4164, script_len: 11, name_len: 25, tier: 1, flags: 0, warp_x: 0.0f32, warp_y: 0.0f32, warp_z: 0.0f32 },
    ScriptStageRec { stage1_hash: 0x78A17F6Au32, script_off: 4189, name_off: 4201, script_len: 12, name_len: 26, tier: 1, flags: 1, warp_x: 0.0f32, warp_y: 0.0f32, warp_z: 0.0f32 },
    ScriptStageRec { stage1_hash: 0x00000000u32, script_off: 4227, name_off: 4241, script_len: 14, name_len: 28, tier: 1, flags: 0, warp_x: 0.0f32, warp_y: 0.0f32, warp_z: 0.0f32 },
    ScriptStageRec { stage1_hash: 0xB17A0668u32, script_off: 4269, name_off: 4282, script_len: 13, name_len: 27, tier: 1, flags: 1, warp_x: 0.0f32, warp_y: 0.0f32, warp_z: 0.0f32 },
    ScriptStageRec { stage1_hash: 0x385D19D0u32, script_off: 4309, name_off: 289, script_len: 22, name_len: 9, tier: 0, flags: 3, warp_x: -2351.5f32, warp_y: -5526.7f32, warp_z: 7.6f32 },
    ScriptStageRec { stage1_hash: 0x33824F3Bu32, script_off: 4331, name_off: 2105, script_len: 19, name_len: 17, tier: 1, flags: 1, warp_x: 0.0f32, warp_y: 0.0f32, warp_z: 0.0f32 },
    ScriptStageRec { stage1_hash: 0x469AE579u32, script_off: 4350, name_off: 3070, script_len: 15, name_len: 14, tier: 1, flags: 1, warp_x: 0.0f32, warp_y: 0.0f32, warp_z: 0.0f32 },
    ScriptStageRec { stage1_hash: 0xA077DF16u32, script_off: 4365, name_off: 3209, script_len: 25, name_len: 13, tier: 1, flags: 1, warp_x: 0.0f32, warp_y: 0.0f32, warp_z: 0.0f32 },
    ScriptStageRec { stage1_hash: 0x7232F359u32, script_off: 4390, name_off: 65, script_len: 15, name_len: 7, tier: 3, flags: 1, warp_x: 0.0f32, warp_y: 0.0f32, warp_z: 0.0f32 },
    ScriptStageRec { stage1_hash: 0xA531E517u32, script_off: 4405, name_off: 1025, script_len: 16, name_len: 11, tier: 3, flags: 1, warp_x: 0.0f32, warp_y: 0.0f32, warp_z: 0.0f32 },
    ScriptStageRec { stage1_hash: 0x33824F3Bu32, script_off: 4421, name_off: 25, script_len: 12, name_len: 12, tier: 0, flags: 1, warp_x: 0.0f32, warp_y: 0.0f32, warp_z: 0.0f32 },
    ScriptStageRec { stage1_hash: 0x2B3A99C3u32, script_off: 4433, name_off: 3222, script_len: 15, name_len: 10, tier: 1, flags: 3, warp_x: 1965.1f32, warp_y: 1165.9f32, warp_z: 6.3f32 },
    ScriptStageRec { stage1_hash: 0x33824F3Bu32, script_off: 4448, name_off: 2722, script_len: 28, name_len: 13, tier: 1, flags: 3, warp_x: -610.6f32, warp_y: 739.5f32, warp_z: 3.8f32 },
    ScriptStageRec { stage1_hash: 0xC66EEA94u32, script_off: 4476, name_off: 2045, script_len: 19, name_len: 17, tier: 1, flags: 1, warp_x: 0.0f32, warp_y: 0.0f32, warp_z: 0.0f32 },
    ScriptStageRec { stage1_hash: 0x5032F67Cu32, script_off: 4495, name_off: 202, script_len: 20, name_len: 11, tier: 0, flags: 3, warp_x: -2741.2f32, warp_y: -6418.5f32, warp_z: 5.3f32 },
    ScriptStageRec { stage1_hash: 0x78A539E2u32, script_off: 4515, name_off: 2580, script_len: 24, name_len: 14, tier: 1, flags: 1, warp_x: 0.0f32, warp_y: 0.0f32, warp_z: 0.0f32 },
    ScriptStageRec { stage1_hash: 0xA5EE01D0u32, script_off: 4539, name_off: 897, script_len: 22, name_len: 15, tier: 0, flags: 1, warp_x: 0.0f32, warp_y: 0.0f32, warp_z: 0.0f32 },
    ScriptStageRec { stage1_hash: 0x3359D291u32, script_off: 4561, name_off: 3415, script_len: 22, name_len: 10, tier: 1, flags: 3, warp_x: -549.4f32, warp_y: 188.9f32, warp_z: 2.6f32 },
    ScriptStageRec { stage1_hash: 0x8B218CAAu32, script_off: 4583, name_off: 226, script_len: 21, name_len: 13, tier: 1, flags: 1, warp_x: 0.0f32, warp_y: 0.0f32, warp_z: 0.0f32 },
    ScriptStageRec { stage1_hash: 0xD16AEB92u32, script_off: 4604, name_off: 100, script_len: 19, name_len: 14, tier: 3, flags: 1, warp_x: 0.0f32, warp_y: 0.0f32, warp_z: 0.0f32 },
    ScriptStageRec { stage1_hash: 0x27EB33D7u32, script_off: 4623, name_off: 987, script_len: 17, name_len: 13, tier: 4, flags: 1, warp_x: 0.0f32, warp_y: 0.0f32, warp_z: 0.0f32 },
    ScriptStageRec { stage1_hash: 0xEE1C0C23u32, script_off: 4640, name_off: 114, script_len: 16, name_len: 8, tier: 0, flags: 1, warp_x: 0.0f32, warp_y: 0.0f32, warp_z: 0.0f32 },
    ScriptStageRec { stage1_hash: 0x33824F3Bu32, script_off: 4656, name_off: 2701, script_len: 19, name_len: 9, tier: 2, flags: 1, warp_x: 0.0f32, warp_y: 0.0f32, warp_z: 0.0f32 },
    ScriptStageRec { stage1_hash: 0x6DB6BC29u32, script_off: 4675, name_off: 2866, script_len: 27, name_len: 12, tier: 1, flags: 1, warp_x: 0.0f32, warp_y: 0.0f32, warp_z: 0.0f32 },
    ScriptStageRec { stage1_hash: 0xBFA9D4DFu32, script_off: 4702, name_off: 1839, script_len: 18, name_len: 15, tier: 1, flags: 1, warp_x: 0.0f32, warp_y: 0.0f32, warp_z: 0.0f32 },
    ScriptStageRec { stage1_hash: 0x25FA704Fu32, script_off: 4720, name_off: 1909, script_len: 16, name_len: 15, tier: 1, flags: 1, warp_x: 0.0f32, warp_y: 0.0f32, warp_z: 0.0f32 },
    ScriptStageRec { stage1_hash: 0xE0D1FFF4u32, script_off: 4736, name_off: 4749, script_len: 13, name_len: 5, tier: 1, flags: 1, warp_x: 0.0f32, warp_y: 0.0f32, warp_z: 0.0f32 },
    ScriptStageRec { stage1_hash: 0x8763E801u32, script_off: 4754, name_off: 2647, script_len: 14, name_len: 11, tier: 1, flags: 1, warp_x: 0.0f32, warp_y: 0.0f32, warp_z: 0.0f32 },
    ScriptStageRec { stage1_hash: 0x33824F3Bu32, script_off: 4768, name_off: 3377, script_len: 19, name_len: 22, tier: 1, flags: 1, warp_x: 0.0f32, warp_y: 0.0f32, warp_z: 0.0f32 },
    ScriptStageRec { stage1_hash: 0x0409ED64u32, script_off: 4787, name_off: 970, script_len: 19, name_len: 17, tier: 1, flags: 3, warp_x: -5339.9f32, warp_y: 3508.6f32, warp_z: 67.4f32 },
    ScriptStageRec { stage1_hash: 0x21B69146u32, script_off: 4806, name_off: 2785, script_len: 14, name_len: 10, tier: 1, flags: 3, warp_x: -2697.9f32, warp_y: -79.0f32, warp_z: 5.2f32 },
    ScriptStageRec { stage1_hash: 0x13AFE7E4u32, script_off: 4820, name_off: 2804, script_len: 8, name_len: 11, tier: 1, flags: 3, warp_x: -850.0f32, warp_y: -1538.2f32, warp_z: 8.4f32 },
    ScriptStageRec { stage1_hash: 0x3B643C5Eu32, script_off: 4828, name_off: 194, script_len: 20, name_len: 8, tier: 4, flags: 1, warp_x: 0.0f32, warp_y: 0.0f32, warp_z: 0.0f32 },
    ScriptStageRec { stage1_hash: 0x5D40B28Du32, script_off: 4848, name_off: 1045, script_len: 10, name_len: 10, tier: 1, flags: 3, warp_x: -5362.9f32, warp_y: 3483.1f32, warp_z: 67.2f32 },
    ScriptStageRec { stage1_hash: 0x7E1F8673u32, script_off: 4858, name_off: 3118, script_len: 25, name_len: 10, tier: 1, flags: 1, warp_x: 0.0f32, warp_y: 0.0f32, warp_z: 0.0f32 },
    ScriptStageRec { stage1_hash: 0x00000000u32, script_off: 4883, name_off: 4895, script_len: 12, name_len: 18, tier: 1, flags: 0, warp_x: 0.0f32, warp_y: 0.0f32, warp_z: 0.0f32 },
    ScriptStageRec { stage1_hash: 0x2ED3A984u32, script_off: 4913, name_off: 4926, script_len: 13, name_len: 18, tier: 0, flags: 1, warp_x: 0.0f32, warp_y: 0.0f32, warp_z: 0.0f32 },
    ScriptStageRec { stage1_hash: 0x15ECD7EAu32, script_off: 4944, name_off: 3432, script_len: 26, name_len: 18, tier: 1, flags: 1, warp_x: 0.0f32, warp_y: 0.0f32, warp_z: 0.0f32 },
    ScriptStageRec { stage1_hash: 0x24BF52EAu32, script_off: 4970, name_off: 860, script_len: 25, name_len: 13, tier: 0, flags: 1, warp_x: 0.0f32, warp_y: 0.0f32, warp_z: 0.0f32 },
    ScriptStageRec { stage1_hash: 0x24BF52EAu32, script_off: 4995, name_off: 2282, script_len: 12, name_len: 11, tier: 1, flags: 1, warp_x: 0.0f32, warp_y: 0.0f32, warp_z: 0.0f32 },
    ScriptStageRec { stage1_hash: 0xCEEF416Bu32, script_off: 5007, name_off: 2385, script_len: 22, name_len: 9, tier: 1, flags: 1, warp_x: 0.0f32, warp_y: 0.0f32, warp_z: 0.0f32 },
    ScriptStageRec { stage1_hash: 0xBFA9D4DFu32, script_off: 5029, name_off: 2336, script_len: 30, name_len: 15, tier: 1, flags: 3, warp_x: -54.7f32, warp_y: 3620.9f32, warp_z: 3.3f32 },
    ScriptStageRec { stage1_hash: 0xB88073D9u32, script_off: 5059, name_off: 2302, script_len: 14, name_len: 25, tier: 1, flags: 3, warp_x: -939.2f32, warp_y: -1250.3f32, warp_z: 4.9f32 },
    ScriptStageRec { stage1_hash: 0xDF503D08u32, script_off: 5073, name_off: 1055, script_len: 9, name_len: 9, tier: 0, flags: 1, warp_x: 0.0f32, warp_y: 0.0f32, warp_z: 0.0f32 },
    ScriptStageRec { stage1_hash: 0xA80D4197u32, script_off: 5082, name_off: 2542, script_len: 11, name_len: 25, tier: 1, flags: 1, warp_x: 0.0f32, warp_y: 0.0f32, warp_z: 0.0f32 },
    ScriptStageRec { stage1_hash: 0xED466D90u32, script_off: 5093, name_off: 5113, script_len: 20, name_len: 12, tier: 1, flags: 1, warp_x: 0.0f32, warp_y: 0.0f32, warp_z: 0.0f32 },
    ScriptStageRec { stage1_hash: 0x33824F3Bu32, script_off: 5125, name_off: 3269, script_len: 19, name_len: 18, tier: 1, flags: 3, warp_x: -2173.7f32, warp_y: -1875.1f32, warp_z: 0.8f32 },
    ScriptStageRec { stage1_hash: 0xA9F4410Au32, script_off: 5144, name_off: 3254, script_len: 17, name_len: 6, tier: 1, flags: 1, warp_x: 0.0f32, warp_y: 0.0f32, warp_z: 0.0f32 },
    ScriptStageRec { stage1_hash: 0x26095281u32, script_off: 5161, name_off: 824, script_len: 12, name_len: 7, tier: 0, flags: 3, warp_x: -2542.4f32, warp_y: -5829.3f32, warp_z: 5.4f32 },
    ScriptStageRec { stage1_hash: 0x00000000u32, script_off: 5173, name_off: 5186, script_len: 13, name_len: 21, tier: 1, flags: 0, warp_x: 0.0f32, warp_y: 0.0f32, warp_z: 0.0f32 },
    ScriptStageRec { stage1_hash: 0xBE41B95Au32, script_off: 5207, name_off: 3321, script_len: 19, name_len: 16, tier: 1, flags: 1, warp_x: 0.0f32, warp_y: 0.0f32, warp_z: 0.0f32 },
    ScriptStageRec { stage1_hash: 0xE3346C3Eu32, script_off: 5226, name_off: 3187, script_len: 19, name_len: 13, tier: 1, flags: 1, warp_x: 0.0f32, warp_y: 0.0f32, warp_z: 0.0f32 },
    ScriptStageRec { stage1_hash: 0x5257E213u32, script_off: 5245, name_off: 2622, script_len: 15, name_len: 16, tier: 1, flags: 1, warp_x: 0.0f32, warp_y: 0.0f32, warp_z: 0.0f32 },
    ScriptStageRec { stage1_hash: 0xA024DD3Fu32, script_off: 5260, name_off: 5277, script_len: 17, name_len: 28, tier: 1, flags: 3, warp_x: -150.2f32, warp_y: -916.4f32, warp_z: 152.9f32 },
    ScriptStageRec { stage1_hash: 0x3422ABAEu32, script_off: 5305, name_off: 5325, script_len: 20, name_len: 31, tier: 1, flags: 3, warp_x: -1575.8f32, warp_y: 635.2f32, warp_z: 3.9f32 },
    ScriptStageRec { stage1_hash: 0x00000000u32, script_off: 5356, name_off: 5370, script_len: 14, name_len: 30, tier: 1, flags: 2, warp_x: -2545.0f32, warp_y: -5814.9f32, warp_z: 3.3f32 },
    ScriptStageRec { stage1_hash: 0xCE3E4642u32, script_off: 5400, name_off: 2402, script_len: 25, name_len: 16, tier: 1, flags: 1, warp_x: 0.0f32, warp_y: 0.0f32, warp_z: 0.0f32 },
    ScriptStageRec { stage1_hash: 0x19BC017Fu32, script_off: 5425, name_off: 1233, script_len: 12, name_len: 13, tier: 1, flags: 1, warp_x: 0.0f32, warp_y: 0.0f32, warp_z: 0.0f32 },
    ScriptStageRec { stage1_hash: 0x7A3EB6BCu32, script_off: 5437, name_off: 2956, script_len: 17, name_len: 16, tier: 1, flags: 1, warp_x: 0.0f32, warp_y: 0.0f32, warp_z: 0.0f32 },
    ScriptStageRec { stage1_hash: 0xB0B4E3AAu32, script_off: 5454, name_off: 2131, script_len: 11, name_len: 11, tier: 1, flags: 1, warp_x: 0.0f32, warp_y: 0.0f32, warp_z: 0.0f32 },
    ScriptStageRec { stage1_hash: 0xEEB48D42u32, script_off: 5465, name_off: 885, script_len: 17, name_len: 12, tier: 0, flags: 3, warp_x: -2352.3f32, warp_y: -5528.4f32, warp_z: 7.4f32 },
    ScriptStageRec { stage1_hash: 0x0D78EDD4u32, script_off: 5482, name_off: 1326, script_len: 22, name_len: 24, tier: 1, flags: 1, warp_x: 0.0f32, warp_y: 0.0f32, warp_z: 0.0f32 },
    ScriptStageRec { stage1_hash: 0xFA84C3FCu32, script_off: 5504, name_off: 1890, script_len: 11, name_len: 6, tier: 1, flags: 1, warp_x: 0.0f32, warp_y: 0.0f32, warp_z: 0.0f32 },
    ScriptStageRec { stage1_hash: 0x7FEFABB6u32, script_off: 5515, name_off: 162, script_len: 21, name_len: 18, tier: 0, flags: 1, warp_x: 0.0f32, warp_y: 0.0f32, warp_z: 0.0f32 },
    ScriptStageRec { stage1_hash: 0x4B450F1Eu32, script_off: 5536, name_off: 3345, script_len: 19, name_len: 7, tier: 1, flags: 1, warp_x: 0.0f32, warp_y: 0.0f32, warp_z: 0.0f32 },
    ScriptStageRec { stage1_hash: 0x5F65CB86u32, script_off: 5555, name_off: 3241, script_len: 18, name_len: 13, tier: 1, flags: 1, warp_x: 0.0f32, warp_y: 0.0f32, warp_z: 0.0f32 },
    ScriptStageRec { stage1_hash: 0x02689BC4u32, script_off: 5573, name_off: 2939, script_len: 12, name_len: 8, tier: 1, flags: 1, warp_x: 0.0f32, warp_y: 0.0f32, warp_z: 0.0f32 },
    ScriptStageRec { stage1_hash: 0xF5C6C29Fu32, script_off: 5585, name_off: 1514, script_len: 8, name_len: 20, tier: 1, flags: 3, warp_x: -1324.7f32, warp_y: -1300.1f32, warp_z: 15.1f32 },
    ScriptStageRec { stage1_hash: 0x7EA21AF5u32, script_off: 5593, name_off: 944, script_len: 11, name_len: 18, tier: 3, flags: 1, warp_x: 0.0f32, warp_y: 0.0f32, warp_z: 0.0f32 },
];
