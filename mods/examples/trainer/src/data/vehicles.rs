//! Compact GTA VI 1.0.2.1 vehicle catalog (329 base + 80 presets = 409 total; 73 Police/Service/Military presets).

pub const VEH_CATS: [&str; 25] = [
    "Super",
    "Sports",
    "Sports Classics",
    "Muscle",
    "Coupes",
    "Sedans",
    "Compacts",
    "SUVs",
    "Off-Road",
    "Pickups & Trucks",
    "Vans",
    "Motorcycles",
    "Bicycles & Mobility",
    "Boats & Watercraft",
    "Helicopters",
    "Planes",
    "Police & Emergency",
    "Military",
    "Commercial",
    "Industrial",
    "Service & Buses",
    "Utility",
    "Trailers",
    "Trains",
    "Damage Variants",
];

pub const CAT_EMERGENCY: u8 = 16;
pub const CAT_MILITARY: u8 = 17;
pub const CAT_SERVICE: u8 = 20;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct VehBaseRec {
    pub hash: u64,
    pub model_off: u32,
    pub name_off: u32,
    pub model_len: u8,
    pub name_len: u8,
    pub cat: u8,
}

impl VehBaseRec {
    #[inline]
    pub fn model(&self) -> &'static str {
        super::slice(STRINGS, self.model_off, self.model_len as usize)
    }
    #[inline]
    pub fn name(&self) -> &'static str {
        super::slice(STRINGS, self.name_off, self.name_len as usize)
    }
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct VehPresetRec {
    pub base_hash: u64,
    pub preset_hash: u32,
    pub name_off: u32,
    pub model_off: u32,
    pub name_len: u8,
    pub model_len: u8,
    pub cat: u8,
    pub is_psm: u8,
}

impl VehPresetRec {
    #[inline]
    pub fn name(&self) -> &'static str {
        super::slice(STRINGS, self.name_off, self.name_len as usize)
    }
    #[inline]
    pub fn model(&self) -> &'static str {
        super::slice(STRINGS, self.model_off, self.model_len as usize)
    }
}

static STRINGS: &str = "emerusProgen EmerusfuriaPiccia FuriaitalirsxGrotti Itali RSXragnoTaci RagnotempestaPegassi TempestathraxTruffade Thraxvi\
telloPegassi VitellozorrussoGranforma ZorrussoakaneDeclasse AkaneanimusObey AnimusbansheeBravado BansheecarbonizzareGrot\
ti CarbonizzarechavosxsDinka Chavos XScomet7Pfister Comet S2coquetteInvetero Coquettecoquette4Invetero Coquette D10cyphe\
rUbermacht CypherdrafterObey 8F Drafterelegy'90 Annis Elegyfr36Fathom FR36futo'85 Karin Futogrouse'92 Willard Grousegrow\
lerPfister GrowlerjugularOcelot JugularneonPfister NeonparagonAscot ParagonpenumbraMaibatsu Penumbrapenumbraff'97 Maibat\
su Penumbra FFraidenCoil Raidenschafter3Benefactor Schafter V12schaftersBenefactor Schafter SspritzBenefactor Spritzsugo\
iDinka SugoisultanEmperor Sultantailgater2Obey Tailgater SvectreEmperor VectrevstrAlbany V-STRwymankitcarReynolds Kit Ca\
rblista2'85 Dinka Blistacheetah2'95 Grotti Cheetahcometretro'88 Pfister Cometcoquette2'64 Invetero Coquetteinfernus2'96 \
Pegassi Infernusmambagt'64 Declasse Mamba GTsentinelclassic2'85 Ubermacht Sentinelsungrazer'61 Sirius Sungrazertransgres\
sor'67 TransgressorboganBravado Boganbuccaneer'65 Albany Buccaneerbuffalo'07 Bravado Buffalobuffalo6'19 Bravado Buffaloc\
hino'65 Dundreary Chinodevanity'59 Albany Devanitydeviant'72 Schyster DeviantdominatorVapid Dominatordominator7Vapid Dom\
inator ASPdominator9Vapid Dominator GTdominatorclassic'65 Vapid Dominatorgauntlet4Bravado Gauntlet Hellfiregauntlet5'69 \
Bravado Gauntlet Customhermes'50 Albany Hermeshustler'32 Vapid Hustlerimpaler5'95 Declasse Impaler SZimpaler6'80 Declass\
e Impalermanana'77 Albany Mananaphoenix'77 Imponte Phoenixpicador'72 Declasse Picadorruiner'82 Imponte Ruinerslamvan'56 \
Vapid Slamvanstallion'68 Classique Stallionstanier55'55 Vapid Staniertulip'72 Declasse Tuliptulip2'78 Declasse Tulip M-1\
00vamos'74 Declasse Vamosvigero3Declasse Vigero ZX Convertiblepmp700Schyster PMP 700shifterVapid Shifterwindsor2Buckingh\
am Windsor Dropzion2Ubermacht APOCarcturus'93 Dundreary Arcturusasterope2Karin Asterope GZclarionClarionemperor'85 Alban\
y Emperorferoci'98 Karin FerociintruderKarin Intruderlasso'90 Willard Lassomeritlx'20 Declasse Impalermoocher'83 Willard\
\x20Moocherparkland'71 Declasse ParklandprimoAlbany Primostanier'98 Vapid Stanierstanierg2Vapid Stanier G2trotter'95 Willar\
d TrotterwillardTransientwoodland'85 Schyster WoodlandaphidBravado AphidgretaBF GretaiotaMaibatsu IotalowlineVapid Lowli\
netaoNagasaki TaovivaniteKarin VivanitealeutianVapid AleutianallanderKarin AllanderastronPfister Astronballer2Gallivante\
r Ballerballer8Gallivanter Baller ST-Dcavalcade3Albany Cavalcade XLdoradoBravado DoradodubstaBenefactor DubstagrangerDec\
lasse Grangergranger3600lxDeclasse Granger 3600LXgresleyxtBravado Gresley XTjubileeBuckingham Jubileelandstalker2Dundrea\
ry Landstalker XLmesaCanis MesamontagneVapid MontagnemontagnexlVapid Montagne XLpatriot3'92 Mammoth PatriotreblagtsUberm\
acht Rebla GTSschutzenBenefactor SchutzentorosPegassi TorosxlsBenefactor XLSbandito'77 BF Banditobfinjection4'73 Injecti\
onblastMer-Can Blastblazer4Nagasaki Street Blazercrawler'82 Canis Crawlerdominatorbuggy'67 Dominator Buggydzy200DZY 200d\
zy80DZY 80hellion'95 Annis HellionkamachoCanis KamachomarshallVapid MarshalloutlawMer-Can Outlawrancher'86 Declasse Ranc\
herrebel'84 Karin RebelriataVapid Riatariataclassic'70 Vapid RiataswampBravado Swamp BlasterverusDinka VeruswastelanderH\
VY WastelanderbisonBravado Bisonbison1800Bravado Bison 1800bison3800Bravado Bison 3800bison4'95 Bravado Bisonbison900'95\
\x20Bravado Bison 900bobcatxl'84 Declasse Bobcat XLcaracara4x4Vapid Caracara 4x4contenderKarin Contenderdeclasse500'55 Decl\
asse Bobcat 500ganado'70 Vapid Ganadoguardiantx2Vapid Guardian TX2montagnepuVapid Montagne PickupreclaimerVapid Reclaime\
rreclaimerclassic'70 Vapid Reclaimersandking_4drVapid Sandking XLsandkingxtVapid Sandking XTwalton'81 Declasse Waltonyos\
emite'67 Declasse Yosemiteyosemite1500Declasse Yosemite 1500boxvilleBrute Boxvilleburrito'98 Declasse Burritojourney'78 \
Osprey JourneyminivanBravado SojournrumpoVapid RumpospeedoVapid SpeedotacoBrute Taco Vanyouga2'74 Bravado Yougayougaxl'7\
9 Bravado Youga XLalvinov1Principe Alvino V1avarusLCC Avarusblade500Blade 500carbonrsNagasaki Carbon RScliffhanger'72 We\
stern CliffhangerdoubleDinka Double-Tenduro'72 Dinka EnduroesskeyPrincipe EsskeyfcrUbermacht FCR 1000lectroPrincipe Lect\
romanchezMaibatsu Mancheznightblade2Western NightbladenimbeNagasaki NimbepulsebikePulsebikesanchezMaibatsu Sanchezsfb100\
0Nagasaki SFB 1000sovereign107Western Sovereign 107zombiebWestern Zombie BobberbmxTuff BMXcruiserWalter CruisercrusherWa\
lter CrushereboostShift-E FAN-EerodeDel Perro ErodelombikeWalter LombikemobilityscooterBoomazoomscorcherDel Perro Scorch\
ertribikeEndurex AerobikewheelchairWheelchairairgatorAirgator Airboat 09azureSeashark AzurebomboraBombora S23 CCScalderC\
alder CB69crakeDecker CrakecretaceanRugger CretaceandibnahCalder DibnahdinghyDingus ComoflatdeckHulls FlatdeckfortuneRug\
ger FortunehemmingRugger HemminginflatableflamingoInflatable FlamingoinflatabletowringInflatable TowringjetmaxJetmaxkaya\
kCrest KayaklurepredatorL35PmarquisCalder MarquisnepaDingus NepapontoonHulls PontoonrhodeRugger RhodeseacabHulls Seacabs\
eaenchantressSea EnchantressseasharkHydroblastsednaSeashark SednashasaCalder ShasaskivvyLure Predator L20Sspeeder700gtSp\
eeder 700 GTsqualoShitzu SqualotorlanCalder TorlanvoyagerVoyageryakurunaCalder YakurunaannihilatorAnnihilatorbuzzardBott\
cher BuzzardcargobobHauners CargobobmaverickBuckingham MaverickseasparrowNagasaki Sea SparrowsupervolitoSuperVolitoswift\
Buckingham SwiftvolatusBuckingham Volatus216cstreamerStreamer 216-CairmuleAirmuledodoMammoth DododusterBottcher Dusterdu\
ster2Lapwing 300-HjetBottcher 020jet2Bottcher 015AmallardLapwing MallardmammatusLapwing MammatusnimbusLapwing Nimbussham\
alBuckingham ShamalambulanceDeclasse Ambulanceambulance2Interstate AmbulancecoastguardDingus Gardafiretruk2MTL Pumperpol\
mavBuckingham Police MaverickriotBrute Police RiotapcHauners APCbrigadeHauners BrigadelazerHauners P-996 LAZERrhinoHaune\
rs Rhino TankridgwayHauners RidgwayvalkyrieBuckingham Valkyriebenson'97 Interstate BensonbiffCartright BiffhaulerCartrig\
ht Haulermb210JoBuilt MB2-10muleMaibatsu MulepackerMTL Packerphantom3'81 JoBuilt Phantom Customstockade'99 Interstate St\
ockadebulldozerHVY BulldozercraneMTL CR5013diggerB3000 ExcavatordumpDumpforkliftLiftarubbleJoBuilt RubbletelehandlerTH42\
\x20TelehandlertiptruckDeclasse D7700airbusWhiffler Airport Busbus2Whiffler BuscoachWhiffler DashoundrentalbusBrute Rental \
BusshuttleVapid ShuttleairtugHVY AirtugcaddyMaibatsu Caddycaddy2'82 Maibatsu Caddyfurrowtc2350Furrow TC 2350golfcarthotr\
od'32 Vapid GolfermuckspreaderMuckerripleyBrute RipleysprayerSprayerspreaderSpreadertowtruck'80 Interstate Yankeetractor\
2'99 Jack Sheepe FieldmasterbaletrailerBale TrailerfreighttrailerFreight TrailergraintrailerGrain TrailerquadtrailerQuad\
\x20TrailertraileradvertAdvert Trailertrailerbaggage1Baggage Trailertrailerbaggage2trailerboats1Boat Trailertrailerboats2tr\
ailerboats3trailerboats4trailerboats5trailerboxTrailertrailercartrailerfoodtrailerfueltrailergeneratortrailergooseneckGo\
oseneck TrailertrailerjetfueltrailerlivestocktrailermotorbiketrailersTrailerstrailersmalltrailersmokertrailertiptraileru\
ld1traileruld2trailerwymanWyman TrailerfreightFreight '86freightcarFreight CarfreightgrainFreight GrainmetromuleMetromul\
emetrotrain2MetrotraintankercarTankertrainAML 205traincar2AML C2bus2_dmgWhiffler Bus (Damaged)bus2_fragWhiffler Bus (Fra\
gment)Invetero Coquette D10 (Wrapped 1)Invetero Coquette D10 (Wrapped 2)Pegassi Tempesta (Wrapped 1)Pegassi Tempesta (Wr\
apped 2)Pegassi Tempesta (Black)Gruppe Sechs StockadeDel Perro Scorcher (Version 2)Declasse Ambulance 1Declasse Ambulanc\
e 2Declasse Ambulance 3Declasse Ambulance 4Declasse Ambulance 5Declasse Ambulance 6Interstate Ambulance (Alternate)Polic\
e APCPolice Bison 1800 1Police Bison 1800 2Police BlastPolice BrigadePolice Buffalo (2007)Police Buffalo 1Police Buffalo\
\x202Police Buffalo 3Police Buzzard 1Police Buzzard 2Police Buzzard 3Police Buzzard 4Police Buzzard 5Police Garda 1Police G\
arda 2Police Garda 3Police Garda 4Police CoquettePolice ComoPolice Gauntlet 1Police Gauntlet 2Police GrangerCoast Guard \
Granger 3600LXPolice LandstalkerPolice Lowline 1Police Lowline 2Police Lowline 3Police Lowline 4Police Lowline 5Police L\
owline 6Police LurepredatorPolice MontagnePolice Maverick 1Police Maverick 2Police Maverick 3Police Maverick 4Police Mav\
erick 5Police Maverick 6Police Maverick 7Police Maverick 8Police Maverick 9Police Maverick 10Police RhodePolice Riot 1Po\
lice Riot 2Police Riot 3Police Riot (Standard Kit) 1Police Riot (Standard Kit) 2Police Stanier G2 1Police Stanier G2 2Po\
lice Stanier G2 3Police Stanier G2 4Police TempestaPolice VerusMilitary Patriot 1Military Patriot 2Military Patriot 3Mil\
itary Patriot 4Whiffler Bus (Alternate)Sojourn TaxiMTL Packer (Alternate)Stanier G2 Taxi 1Stanier G2 Taxi 2Stanier G2 Ta\
xi 3Lifeguard Verus";

pub static BASE_VEHICLES: [VehBaseRec; 329] = [
    VehBaseRec { hash: 0x9132B1FA6B156C7Cu64, model_off: 0, model_len: 6, name_off: 6, name_len: 13, cat: 0 },
    VehBaseRec { hash: 0x53A3F4AE497E0C3Bu64, model_off: 19, model_len: 5, name_off: 24, name_len: 12, cat: 0 },
    VehBaseRec { hash: 0xFC18EF4CCE88602Du64, model_off: 36, model_len: 8, name_off: 44, name_len: 16, cat: 0 },
    VehBaseRec { hash: 0x5CC62112F58B4E42u64, model_off: 60, model_len: 5, name_off: 65, name_len: 10, cat: 0 },
    VehBaseRec { hash: 0xC5DFEB180225A12Au64, model_off: 75, model_len: 8, name_off: 83, name_len: 16, cat: 0 },
    VehBaseRec { hash: 0x98616824B640027Au64, model_off: 99, model_len: 5, name_off: 104, name_len: 14, cat: 0 },
    VehBaseRec { hash: 0xB6D4DCD1E5ACCBE0u64, model_off: 118, model_len: 7, name_off: 125, name_len: 15, cat: 0 },
    VehBaseRec { hash: 0xE2DB600C92AC9F01u64, model_off: 140, model_len: 8, name_off: 148, name_len: 18, cat: 0 },
    VehBaseRec { hash: 0x81C17FD1616D25F4u64, model_off: 166, model_len: 5, name_off: 171, name_len: 14, cat: 1 },
    VehBaseRec { hash: 0xDA58F0E6EFC40711u64, model_off: 185, model_len: 6, name_off: 191, name_len: 11, cat: 1 },
    VehBaseRec { hash: 0x4892BE1F9E76DE37u64, model_off: 202, model_len: 7, name_off: 209, name_len: 15, cat: 1 },
    VehBaseRec { hash: 0xAB50F48174204E80u64, model_off: 224, model_len: 12, name_off: 236, name_len: 19, cat: 1 },
    VehBaseRec { hash: 0x08B52B6B0C6D8F2Cu64, model_off: 255, model_len: 8, name_off: 263, name_len: 15, cat: 1 },
    VehBaseRec { hash: 0xF061C09618DF81F2u64, model_off: 278, model_len: 6, name_off: 284, name_len: 16, cat: 1 },
    VehBaseRec { hash: 0xEAAF21F38026627Du64, model_off: 300, model_len: 8, name_off: 308, name_len: 17, cat: 1 },
    VehBaseRec { hash: 0x96F79E5E3405B7E9u64, model_off: 325, model_len: 9, name_off: 334, name_len: 21, cat: 1 },
    VehBaseRec { hash: 0x321B763D05866BADu64, model_off: 355, model_len: 6, name_off: 361, name_len: 16, cat: 1 },
    VehBaseRec { hash: 0x23C17EE8ED35894Au64, model_off: 377, model_len: 7, name_off: 384, name_len: 15, cat: 1 },
    VehBaseRec { hash: 0xD3A19CECE719C563u64, model_off: 399, model_len: 5, name_off: 404, name_len: 15, cat: 1 },
    VehBaseRec { hash: 0xD8AD81C94214C243u64, model_off: 419, model_len: 4, name_off: 423, name_len: 11, cat: 1 },
    VehBaseRec { hash: 0x4C4015FEB328AF2Cu64, model_off: 434, model_len: 4, name_off: 438, name_len: 14, cat: 1 },
    VehBaseRec { hash: 0xD9B8ECE077B55D68u64, model_off: 452, model_len: 6, name_off: 458, name_len: 18, cat: 1 },
    VehBaseRec { hash: 0x45F41128D3E3CCE2u64, model_off: 476, model_len: 7, name_off: 483, name_len: 15, cat: 1 },
    VehBaseRec { hash: 0x910B1F8191B0BE04u64, model_off: 498, model_len: 7, name_off: 505, name_len: 14, cat: 1 },
    VehBaseRec { hash: 0xE37CF089BDAFE9F0u64, model_off: 519, model_len: 4, name_off: 523, name_len: 12, cat: 1 },
    VehBaseRec { hash: 0xD97CB42A0C5CC67Du64, model_off: 535, model_len: 7, name_off: 542, name_len: 13, cat: 1 },
    VehBaseRec { hash: 0xF213540D1A44A7F7u64, model_off: 555, model_len: 8, name_off: 563, name_len: 17, cat: 1 },
    VehBaseRec { hash: 0xAB82B7E169E2278Eu64, model_off: 580, model_len: 10, name_off: 590, name_len: 24, cat: 1 },
    VehBaseRec { hash: 0xF2126B1FE8E6E83Cu64, model_off: 614, model_len: 6, name_off: 620, name_len: 11, cat: 1 },
    VehBaseRec { hash: 0x503D4B6178ED53FFu64, model_off: 631, model_len: 9, name_off: 640, name_len: 23, cat: 1 },
    VehBaseRec { hash: 0xFC18BB001EEEAB2Fu64, model_off: 663, model_len: 9, name_off: 672, name_len: 21, cat: 1 },
    VehBaseRec { hash: 0xCECE28CC3ED61D3Eu64, model_off: 693, model_len: 6, name_off: 699, name_len: 17, cat: 1 },
    VehBaseRec { hash: 0x370BE17E0B6B7ED5u64, model_off: 716, model_len: 5, name_off: 721, name_len: 11, cat: 1 },
    VehBaseRec { hash: 0x17E47FD641C94862u64, model_off: 732, model_len: 6, name_off: 738, name_len: 14, cat: 1 },
    VehBaseRec { hash: 0x973E6181F0D879DDu64, model_off: 752, model_len: 10, name_off: 762, name_len: 16, cat: 1 },
    VehBaseRec { hash: 0xCAD62DB35E82D608u64, model_off: 778, model_len: 6, name_off: 784, name_len: 14, cat: 1 },
    VehBaseRec { hash: 0xFD47A5EC186F2E11u64, model_off: 798, model_len: 4, name_off: 802, name_len: 12, cat: 1 },
    VehBaseRec { hash: 0x4D7D198C1208432Du64, model_off: 814, model_len: 11, name_off: 825, name_len: 16, cat: 1 },
    VehBaseRec { hash: 0x2C2AED8CDC208C27u64, model_off: 841, model_len: 7, name_off: 848, name_len: 16, cat: 2 },
    VehBaseRec { hash: 0xA7F6AF9F0637077Cu64, model_off: 864, model_len: 8, name_off: 872, name_len: 18, cat: 2 },
    VehBaseRec { hash: 0xD13C87879EDBAE35u64, model_off: 890, model_len: 10, name_off: 900, name_len: 17, cat: 2 },
    VehBaseRec { hash: 0xD71B36A1BD18A62Cu64, model_off: 917, model_len: 9, name_off: 926, name_len: 21, cat: 2 },
    VehBaseRec { hash: 0x541613F9417C82BAu64, model_off: 947, model_len: 9, name_off: 956, name_len: 20, cat: 2 },
    VehBaseRec { hash: 0x7BC49229355A3150u64, model_off: 976, model_len: 7, name_off: 983, name_len: 21, cat: 2 },
    VehBaseRec { hash: 0x4956E53AFB9AE09Au64, model_off: 1004, model_len: 16, name_off: 1020, name_len: 22, cat: 2 },
    VehBaseRec { hash: 0x4491DD0C59FF2889u64, model_off: 1042, model_len: 9, name_off: 1051, name_len: 20, cat: 2 },
    VehBaseRec { hash: 0x72439F02BA1A9AC3u64, model_off: 1071, model_len: 12, name_off: 1083, name_len: 16, cat: 2 },
    VehBaseRec { hash: 0xF2AE22B4FF884488u64, model_off: 1099, model_len: 5, name_off: 1104, name_len: 13, cat: 3 },
    VehBaseRec { hash: 0x5E9E7A5F19DC7A1Au64, model_off: 1117, model_len: 9, name_off: 1126, name_len: 20, cat: 3 },
    VehBaseRec { hash: 0x4A107770FE63D53Au64, model_off: 1146, model_len: 7, name_off: 1153, name_len: 19, cat: 3 },
    VehBaseRec { hash: 0x006FB8715D528CAEu64, model_off: 1172, model_len: 8, name_off: 1180, name_len: 19, cat: 3 },
    VehBaseRec { hash: 0x6B51DDE796318472u64, model_off: 1199, model_len: 5, name_off: 1204, name_len: 19, cat: 3 },
    VehBaseRec { hash: 0xE0E74980BEB45423u64, model_off: 1223, model_len: 8, name_off: 1231, name_len: 19, cat: 3 },
    VehBaseRec { hash: 0xA6476A758597B199u64, model_off: 1250, model_len: 7, name_off: 1257, name_len: 20, cat: 3 },
    VehBaseRec { hash: 0x01A1AE9AB2380F78u64, model_off: 1277, model_len: 9, name_off: 1286, name_len: 15, cat: 3 },
    VehBaseRec { hash: 0xC9B18CF6B7CCF553u64, model_off: 1301, model_len: 10, name_off: 1311, name_len: 19, cat: 3 },
    VehBaseRec { hash: 0x72D7BF7ED381CA0Cu64, model_off: 1330, model_len: 10, name_off: 1340, name_len: 18, cat: 3 },
    VehBaseRec { hash: 0x5C47104599AA0B25u64, model_off: 1358, model_len: 16, name_off: 1374, name_len: 19, cat: 3 },
    VehBaseRec { hash: 0x1E4C5B339626C217u64, model_off: 1393, model_len: 9, name_off: 1402, name_len: 25, cat: 3 },
    VehBaseRec { hash: 0x89A0FB6C8537830Eu64, model_off: 1427, model_len: 9, name_off: 1436, name_len: 27, cat: 3 },
    VehBaseRec { hash: 0xD15B07BA93B816BDu64, model_off: 1463, model_len: 6, name_off: 1469, name_len: 17, cat: 3 },
    VehBaseRec { hash: 0x2F81C06CC0A606B0u64, model_off: 1486, model_len: 7, name_off: 1493, name_len: 17, cat: 3 },
    VehBaseRec { hash: 0xA8F68CE7E46E0D83u64, model_off: 1510, model_len: 8, name_off: 1518, name_len: 23, cat: 3 },
    VehBaseRec { hash: 0x263BED25BE0A4AFAu64, model_off: 1541, model_len: 8, name_off: 1549, name_len: 20, cat: 3 },
    VehBaseRec { hash: 0x3FF96578A9E94CCEu64, model_off: 1569, model_len: 6, name_off: 1575, name_len: 17, cat: 3 },
    VehBaseRec { hash: 0x7D409A35DAD5745Bu64, model_off: 1592, model_len: 7, name_off: 1599, name_len: 19, cat: 3 },
    VehBaseRec { hash: 0x0BF60E4074345147u64, model_off: 1618, model_len: 7, name_off: 1625, name_len: 20, cat: 3 },
    VehBaseRec { hash: 0xFD7543F31248CA3Au64, model_off: 1645, model_len: 6, name_off: 1651, name_len: 18, cat: 3 },
    VehBaseRec { hash: 0xC5101D817A676095u64, model_off: 1669, model_len: 7, name_off: 1676, name_len: 17, cat: 3 },
    VehBaseRec { hash: 0x48AE8B3AD2BCF538u64, model_off: 1693, model_len: 8, name_off: 1701, name_len: 22, cat: 3 },
    VehBaseRec { hash: 0xE5735C4129014981u64, model_off: 1723, model_len: 9, name_off: 1732, name_len: 17, cat: 3 },
    VehBaseRec { hash: 0x3D45E1E69EC09232u64, model_off: 1749, model_len: 5, name_off: 1754, name_len: 18, cat: 3 },
    VehBaseRec { hash: 0x606B327520962239u64, model_off: 1772, model_len: 6, name_off: 1778, name_len: 24, cat: 3 },
    VehBaseRec { hash: 0x4D2A4F546914F0A4u64, model_off: 1802, model_len: 5, name_off: 1807, name_len: 18, cat: 3 },
    VehBaseRec { hash: 0x30034415462A23E1u64, model_off: 1825, model_len: 7, name_off: 1832, name_len: 30, cat: 3 },
    VehBaseRec { hash: 0x3907B800D6180FB1u64, model_off: 1862, model_len: 6, name_off: 1868, name_len: 16, cat: 4 },
    VehBaseRec { hash: 0x72B512241F9BB986u64, model_off: 1884, model_len: 7, name_off: 1891, name_len: 13, cat: 4 },
    VehBaseRec { hash: 0xE35F4C932B2E9C3Fu64, model_off: 1904, model_len: 8, name_off: 1912, name_len: 23, cat: 4 },
    VehBaseRec { hash: 0x460AE9E4BC7992D1u64, model_off: 1935, model_len: 5, name_off: 1940, name_len: 14, cat: 4 },
    VehBaseRec { hash: 0x6CA96923A869BA29u64, model_off: 1954, model_len: 8, name_off: 1962, name_len: 22, cat: 5 },
    VehBaseRec { hash: 0x3E06C57806FDECD2u64, model_off: 1984, model_len: 9, name_off: 1993, name_len: 17, cat: 5 },
    VehBaseRec { hash: 0xE8C66FF6F335D9C2u64, model_off: 2010, model_len: 7, name_off: 2017, name_len: 7, cat: 5 },
    VehBaseRec { hash: 0x8DB3B5E206EACA67u64, model_off: 2024, model_len: 7, name_off: 2031, name_len: 18, cat: 5 },
    VehBaseRec { hash: 0x096412BE222F408Bu64, model_off: 2049, model_len: 6, name_off: 2055, name_len: 16, cat: 5 },
    VehBaseRec { hash: 0xF859BABFBA9680C7u64, model_off: 2071, model_len: 8, name_off: 2079, name_len: 14, cat: 5 },
    VehBaseRec { hash: 0xEBFC100021CE01E2u64, model_off: 2093, model_len: 5, name_off: 2098, name_len: 17, cat: 5 },
    VehBaseRec { hash: 0xD955DFF62D34D472u64, model_off: 2115, model_len: 7, name_off: 2122, name_len: 20, cat: 5 },
    VehBaseRec { hash: 0x071F190F26C024CCu64, model_off: 2142, model_len: 7, name_off: 2149, name_len: 19, cat: 5 },
    VehBaseRec { hash: 0xB0BE6E84D970FC62u64, model_off: 2168, model_len: 8, name_off: 2176, name_len: 21, cat: 5 },
    VehBaseRec { hash: 0x334A71C4C0F2E29Eu64, model_off: 2197, model_len: 5, name_off: 2202, name_len: 12, cat: 5 },
    VehBaseRec { hash: 0x72373068D9E0599Eu64, model_off: 2214, model_len: 7, name_off: 2221, name_len: 17, cat: 5 },
    VehBaseRec { hash: 0xBF0A70C52349C98Fu64, model_off: 2238, model_len: 9, name_off: 2247, name_len: 16, cat: 5 },
    VehBaseRec { hash: 0x2559BA9E0E35B891u64, model_off: 2263, model_len: 7, name_off: 2270, name_len: 19, cat: 5 },
    VehBaseRec { hash: 0xB30F87FE30CA5AC0u64, model_off: 2289, model_len: 7, name_off: 2296, name_len: 9, cat: 5 },
    VehBaseRec { hash: 0x78BDE0055076A5DEu64, model_off: 2305, model_len: 8, name_off: 2313, name_len: 21, cat: 5 },
    VehBaseRec { hash: 0x64C00B97DCD65192u64, model_off: 2334, model_len: 5, name_off: 2339, name_len: 13, cat: 6 },
    VehBaseRec { hash: 0x1A57DBC37E9F7092u64, model_off: 2352, model_len: 5, name_off: 2357, name_len: 8, cat: 6 },
    VehBaseRec { hash: 0x585D8E38D55ED8B4u64, model_off: 2365, model_len: 4, name_off: 2369, name_len: 13, cat: 6 },
    VehBaseRec { hash: 0xE72C86983FEF4C16u64, model_off: 2382, model_len: 7, name_off: 2389, name_len: 13, cat: 6 },
    VehBaseRec { hash: 0xFA7E8F53297907DCu64, model_off: 2402, model_len: 3, name_off: 2405, name_len: 12, cat: 6 },
    VehBaseRec { hash: 0xBCAF15C845737BDDu64, model_off: 2417, model_len: 8, name_off: 2425, name_len: 14, cat: 6 },
    VehBaseRec { hash: 0x96CED66C211414EDu64, model_off: 2439, model_len: 8, name_off: 2447, name_len: 14, cat: 7 },
    VehBaseRec { hash: 0xF6A2671DB763F034u64, model_off: 2461, model_len: 8, name_off: 2469, name_len: 14, cat: 7 },
    VehBaseRec { hash: 0x233129AD7F008CCFu64, model_off: 2483, model_len: 6, name_off: 2489, name_len: 14, cat: 7 },
    VehBaseRec { hash: 0xAC66DA55BED1EB5Fu64, model_off: 2503, model_len: 7, name_off: 2510, name_len: 18, cat: 7 },
    VehBaseRec { hash: 0x40992EE4E6B8203Du64, model_off: 2528, model_len: 7, name_off: 2535, name_len: 23, cat: 7 },
    VehBaseRec { hash: 0xE10EC77986103679u64, model_off: 2558, model_len: 10, name_off: 2568, name_len: 19, cat: 7 },
    VehBaseRec { hash: 0x109C27150483CB0Fu64, model_off: 2587, model_len: 6, name_off: 2593, name_len: 14, cat: 7 },
    VehBaseRec { hash: 0x2E0B7176D1978A5Cu64, model_off: 2607, model_len: 6, name_off: 2613, name_len: 17, cat: 7 },
    VehBaseRec { hash: 0x1226EFAFEE3CCE80u64, model_off: 2630, model_len: 7, name_off: 2637, name_len: 16, cat: 7 },
    VehBaseRec { hash: 0xEAA63C6E490A96D5u64, model_off: 2653, model_len: 13, name_off: 2666, name_len: 23, cat: 7 },
    VehBaseRec { hash: 0x879E06ECBD2569E2u64, model_off: 2689, model_len: 9, name_off: 2698, name_len: 18, cat: 7 },
    VehBaseRec { hash: 0xDFEDAFE6AF0544CAu64, model_off: 2716, model_len: 7, name_off: 2723, name_len: 18, cat: 7 },
    VehBaseRec { hash: 0x0969E976D376E60Bu64, model_off: 2741, model_len: 12, name_off: 2753, name_len: 24, cat: 7 },
    VehBaseRec { hash: 0xBFB1B6CF400D352Au64, model_off: 2777, model_len: 4, name_off: 2781, name_len: 10, cat: 7 },
    VehBaseRec { hash: 0xAB8A9425D879B1C4u64, model_off: 2791, model_len: 8, name_off: 2799, name_len: 14, cat: 7 },
    VehBaseRec { hash: 0xA50F1E0137DD851Fu64, model_off: 2813, model_len: 10, name_off: 2823, name_len: 17, cat: 7 },
    VehBaseRec { hash: 0x4F973E5E23201EB3u64, model_off: 2840, model_len: 8, name_off: 2848, name_len: 19, cat: 7 },
    VehBaseRec { hash: 0x98DF87F7F6F8963Du64, model_off: 2867, model_len: 8, name_off: 2875, name_len: 19, cat: 7 },
    VehBaseRec { hash: 0x2334AD44ED971FF4u64, model_off: 2894, model_len: 8, name_off: 2902, name_len: 19, cat: 7 },
    VehBaseRec { hash: 0xA01897A6CC17886Au64, model_off: 2921, model_len: 5, name_off: 2926, name_len: 13, cat: 7 },
    VehBaseRec { hash: 0x4BAA0F622BBAB2ADu64, model_off: 2939, model_len: 3, name_off: 2942, name_len: 14, cat: 7 },
    VehBaseRec { hash: 0xAE4C6DB4025AB2FEu64, model_off: 2956, model_len: 7, name_off: 2963, name_len: 14, cat: 8 },
    VehBaseRec { hash: 0xE1548070616D0EAAu64, model_off: 2977, model_len: 12, name_off: 2989, name_len: 13, cat: 8 },
    VehBaseRec { hash: 0xFDA9BEA1D416F987u64, model_off: 3002, model_len: 5, name_off: 3007, name_len: 13, cat: 8 },
    VehBaseRec { hash: 0xF72D33977C9E3BBBu64, model_off: 3020, model_len: 7, name_off: 3027, name_len: 22, cat: 8 },
    VehBaseRec { hash: 0xAEBBE86DFF3FAC68u64, model_off: 3049, model_len: 7, name_off: 3056, name_len: 17, cat: 8 },
    VehBaseRec { hash: 0x10B562DEC1E138AAu64, model_off: 3073, model_len: 14, name_off: 3087, name_len: 19, cat: 8 },
    VehBaseRec { hash: 0xA63BAA8E11CBBCFFu64, model_off: 3106, model_len: 6, name_off: 3112, name_len: 7, cat: 8 },
    VehBaseRec { hash: 0x82626DC593D0A997u64, model_off: 3119, model_len: 5, name_off: 3124, name_len: 6, cat: 8 },
    VehBaseRec { hash: 0xFDF0D712CD97F52Cu64, model_off: 3130, model_len: 7, name_off: 3137, name_len: 17, cat: 8 },
    VehBaseRec { hash: 0x42DC813EB4C33611u64, model_off: 3154, model_len: 7, name_off: 3161, name_len: 13, cat: 8 },
    VehBaseRec { hash: 0x218ED6596DF2B209u64, model_off: 3174, model_len: 8, name_off: 3182, name_len: 14, cat: 8 },
    VehBaseRec { hash: 0x047F7E807B407545u64, model_off: 3196, model_len: 6, name_off: 3202, name_len: 14, cat: 8 },
    VehBaseRec { hash: 0xFDC2384703533C75u64, model_off: 3216, model_len: 7, name_off: 3223, name_len: 20, cat: 8 },
    VehBaseRec { hash: 0xE6D023B848F1A02Cu64, model_off: 3243, model_len: 5, name_off: 3248, name_len: 15, cat: 8 },
    VehBaseRec { hash: 0x1798B68C10F9C5D6u64, model_off: 3263, model_len: 5, name_off: 3268, name_len: 11, cat: 8 },
    VehBaseRec { hash: 0xFD9FB6022CD2E727u64, model_off: 3279, model_len: 12, name_off: 3291, name_len: 15, cat: 8 },
    VehBaseRec { hash: 0x1064EA864C37F874u64, model_off: 3306, model_len: 5, name_off: 3311, name_len: 21, cat: 8 },
    VehBaseRec { hash: 0x4B82320CC5293143u64, model_off: 3332, model_len: 5, name_off: 3337, name_len: 11, cat: 8 },
    VehBaseRec { hash: 0x37BBC46694970469u64, model_off: 3348, model_len: 11, name_off: 3359, name_len: 15, cat: 8 },
    VehBaseRec { hash: 0x81BDC927EE9C8D03u64, model_off: 3374, model_len: 5, name_off: 3379, name_len: 13, cat: 9 },
    VehBaseRec { hash: 0x090032E09079F6FEu64, model_off: 3392, model_len: 9, name_off: 3401, name_len: 18, cat: 9 },
    VehBaseRec { hash: 0x8F3AF4A6D6096AE5u64, model_off: 3419, model_len: 9, name_off: 3428, name_len: 18, cat: 9 },
    VehBaseRec { hash: 0x6034E585C058FD02u64, model_off: 3446, model_len: 6, name_off: 3452, name_len: 17, cat: 9 },
    VehBaseRec { hash: 0x9F29DF31FB88898Fu64, model_off: 3469, model_len: 8, name_off: 3477, name_len: 21, cat: 9 },
    VehBaseRec { hash: 0x5003005B5D442414u64, model_off: 3498, model_len: 8, name_off: 3506, name_len: 22, cat: 9 },
    VehBaseRec { hash: 0x72FF33CB56CBAFCBu64, model_off: 3528, model_len: 11, name_off: 3539, name_len: 18, cat: 9 },
    VehBaseRec { hash: 0xDEAC79748CD8CB2Cu64, model_off: 3557, model_len: 9, name_off: 3566, name_len: 15, cat: 9 },
    VehBaseRec { hash: 0xB9B9435DF4F32CE5u64, model_off: 3581, model_len: 11, name_off: 3592, name_len: 23, cat: 9 },
    VehBaseRec { hash: 0x65A46D35B8A9CFADu64, model_off: 3615, model_len: 6, name_off: 3621, name_len: 16, cat: 9 },
    VehBaseRec { hash: 0xA3BA78A119B73731u64, model_off: 3637, model_len: 11, name_off: 3648, name_len: 18, cat: 9 },
    VehBaseRec { hash: 0xF8725D4D916C3935u64, model_off: 3666, model_len: 10, name_off: 3676, name_len: 21, cat: 9 },
    VehBaseRec { hash: 0x2C53994D504CB073u64, model_off: 3697, model_len: 9, name_off: 3706, name_len: 15, cat: 9 },
    VehBaseRec { hash: 0x272CFEA2B47C0A26u64, model_off: 3721, model_len: 16, name_off: 3737, name_len: 19, cat: 9 },
    VehBaseRec { hash: 0x5414B212485DF7C9u64, model_off: 3756, model_len: 12, name_off: 3768, name_len: 17, cat: 9 },
    VehBaseRec { hash: 0x0BC314DB3E5FF14Fu64, model_off: 3785, model_len: 10, name_off: 3795, name_len: 17, cat: 9 },
    VehBaseRec { hash: 0xB74B3DC9EF39491Eu64, model_off: 3812, model_len: 6, name_off: 3818, name_len: 19, cat: 9 },
    VehBaseRec { hash: 0x3A3B70BC9FAEDEE9u64, model_off: 3837, model_len: 8, name_off: 3845, name_len: 21, cat: 9 },
    VehBaseRec { hash: 0x896C98E9E590C2EBu64, model_off: 3866, model_len: 12, name_off: 3878, name_len: 22, cat: 9 },
    VehBaseRec { hash: 0xEFBDE46D13A6E565u64, model_off: 3900, model_len: 8, name_off: 3908, name_len: 14, cat: 10 },
    VehBaseRec { hash: 0x6D2E53BDC0867BE1u64, model_off: 3922, model_len: 7, name_off: 3929, name_len: 20, cat: 10 },
    VehBaseRec { hash: 0x21D5061307A28EDCu64, model_off: 3949, model_len: 7, name_off: 3956, name_len: 18, cat: 10 },
    VehBaseRec { hash: 0xAFB9906D03F76A66u64, model_off: 3974, model_len: 7, name_off: 3981, name_len: 15, cat: 10 },
    VehBaseRec { hash: 0xF1F7FF01F23FE089u64, model_off: 3996, model_len: 5, name_off: 4001, name_len: 11, cat: 10 },
    VehBaseRec { hash: 0xFBE64412FD712CE6u64, model_off: 4012, model_len: 6, name_off: 4018, name_len: 12, cat: 10 },
    VehBaseRec { hash: 0x17CBD2686317A450u64, model_off: 4030, model_len: 4, name_off: 4034, name_len: 14, cat: 10 },
    VehBaseRec { hash: 0x9694FFEC76339500u64, model_off: 4048, model_len: 6, name_off: 4054, name_len: 17, cat: 10 },
    VehBaseRec { hash: 0x96E180FBD7265F71u64, model_off: 4071, model_len: 7, name_off: 4078, name_len: 20, cat: 10 },
    VehBaseRec { hash: 0x303FCE14BF767611u64, model_off: 4098, model_len: 8, name_off: 4106, name_len: 18, cat: 11 },
    VehBaseRec { hash: 0x94A0AD092C470C9Du64, model_off: 4124, model_len: 6, name_off: 4130, name_len: 10, cat: 11 },
    VehBaseRec { hash: 0x0AF5430C4343839Eu64, model_off: 4140, model_len: 8, name_off: 4148, name_len: 9, cat: 11 },
    VehBaseRec { hash: 0x736D06980A834213u64, model_off: 4157, model_len: 8, name_off: 4165, name_len: 18, cat: 11 },
    VehBaseRec { hash: 0x0664E3ECEF2012C2u64, model_off: 4183, model_len: 11, name_off: 4194, name_len: 23, cat: 11 },
    VehBaseRec { hash: 0xBBE573F0B7DA49A8u64, model_off: 4217, model_len: 6, name_off: 4223, name_len: 14, cat: 11 },
    VehBaseRec { hash: 0xC63881012176A9D4u64, model_off: 4237, model_len: 6, name_off: 4243, name_len: 16, cat: 11 },
    VehBaseRec { hash: 0x87B6C9B709DD0B2Fu64, model_off: 4259, model_len: 6, name_off: 4265, name_len: 15, cat: 11 },
    VehBaseRec { hash: 0xC7F646CD87F9A2F4u64, model_off: 4280, model_len: 3, name_off: 4283, name_len: 18, cat: 11 },
    VehBaseRec { hash: 0x3E6C5CF47EB6609Du64, model_off: 4301, model_len: 6, name_off: 4307, name_len: 15, cat: 11 },
    VehBaseRec { hash: 0x502184DCCEADEC47u64, model_off: 4322, model_len: 7, name_off: 4329, name_len: 16, cat: 11 },
    VehBaseRec { hash: 0xA31EFFE428B7274Cu64, model_off: 4345, model_len: 11, name_off: 4356, name_len: 18, cat: 11 },
    VehBaseRec { hash: 0xA4E829B7E368EF47u64, model_off: 4374, model_len: 5, name_off: 4379, name_len: 14, cat: 11 },
    VehBaseRec { hash: 0x036FE6FD0A3959A0u64, model_off: 4393, model_len: 9, name_off: 4402, name_len: 9, cat: 11 },
    VehBaseRec { hash: 0x10D323D555AC74DBu64, model_off: 4411, model_len: 7, name_off: 4418, name_len: 16, cat: 11 },
    VehBaseRec { hash: 0x074C429DDE950BC5u64, model_off: 4434, model_len: 7, name_off: 4441, name_len: 17, cat: 11 },
    VehBaseRec { hash: 0x9E726DFFC8D22DECu64, model_off: 4458, model_len: 12, name_off: 4470, name_len: 21, cat: 11 },
    VehBaseRec { hash: 0xABC6A0AF403D7B74u64, model_off: 4491, model_len: 7, name_off: 4498, name_len: 21, cat: 11 },
    VehBaseRec { hash: 0x70D54E4D43616BCBu64, model_off: 4519, model_len: 3, name_off: 4522, name_len: 8, cat: 12 },
    VehBaseRec { hash: 0xC90B5928E300DA7Fu64, model_off: 4530, model_len: 7, name_off: 4537, name_len: 14, cat: 12 },
    VehBaseRec { hash: 0x475005FA83394E3Eu64, model_off: 4551, model_len: 7, name_off: 4558, name_len: 14, cat: 12 },
    VehBaseRec { hash: 0x8EA8FC103C513F9Au64, model_off: 4572, model_len: 6, name_off: 4578, name_len: 13, cat: 12 },
    VehBaseRec { hash: 0x80E3E11FE143AFD4u64, model_off: 4591, model_len: 5, name_off: 4596, name_len: 15, cat: 12 },
    VehBaseRec { hash: 0x51FE21298AB08763u64, model_off: 4611, model_len: 7, name_off: 4618, name_len: 14, cat: 12 },
    VehBaseRec { hash: 0x3CBD42C50F146E14u64, model_off: 4632, model_len: 15, name_off: 4647, name_len: 9, cat: 12 },
    VehBaseRec { hash: 0xB8A9409BD69C586Cu64, model_off: 4656, model_len: 8, name_off: 4664, name_len: 18, cat: 12 },
    VehBaseRec { hash: 0xC6886898E7AAE4AFu64, model_off: 4682, model_len: 7, name_off: 4689, name_len: 16, cat: 12 },
    VehBaseRec { hash: 0x7F6580222551992Eu64, model_off: 4705, model_len: 10, name_off: 4715, name_len: 10, cat: 12 },
    VehBaseRec { hash: 0x10880FEC5B245C35u64, model_off: 4725, model_len: 8, name_off: 4733, name_len: 19, cat: 13 },
    VehBaseRec { hash: 0x56A1339AB42CC155u64, model_off: 4752, model_len: 5, name_off: 4757, name_len: 14, cat: 13 },
    VehBaseRec { hash: 0xC82C4ABAAC7897A2u64, model_off: 4771, model_len: 7, name_off: 4778, name_len: 15, cat: 13 },
    VehBaseRec { hash: 0x7929BE798B1D0469u64, model_off: 4793, model_len: 6, name_off: 4799, name_len: 11, cat: 13 },
    VehBaseRec { hash: 0x785D0AEFE4DFABBBu64, model_off: 4810, model_len: 5, name_off: 4815, name_len: 12, cat: 13 },
    VehBaseRec { hash: 0xEB823EA1DAEE0460u64, model_off: 4827, model_len: 9, name_off: 4836, name_len: 16, cat: 13 },
    VehBaseRec { hash: 0x253F459366E7DC59u64, model_off: 4852, model_len: 6, name_off: 4858, name_len: 13, cat: 13 },
    VehBaseRec { hash: 0xCA0D7CD291657C2Au64, model_off: 4871, model_len: 6, name_off: 4877, name_len: 11, cat: 13 },
    VehBaseRec { hash: 0xC5BD523449A93C6Fu64, model_off: 4888, model_len: 8, name_off: 4896, name_len: 14, cat: 13 },
    VehBaseRec { hash: 0x14B868D41CBF2B96u64, model_off: 4910, model_len: 7, name_off: 4917, name_len: 14, cat: 13 },
    VehBaseRec { hash: 0x743D62FABE07D567u64, model_off: 4931, model_len: 7, name_off: 4938, name_len: 14, cat: 13 },
    VehBaseRec { hash: 0x3B2B126772B99471u64, model_off: 4952, model_len: 18, name_off: 4970, name_len: 19, cat: 13 },
    VehBaseRec { hash: 0xB65A13C589DAA389u64, model_off: 4989, model_len: 17, name_off: 5006, name_len: 18, cat: 13 },
    VehBaseRec { hash: 0x71C465A140565342u64, model_off: 5024, model_len: 6, name_off: 5030, name_len: 6, cat: 13 },
    VehBaseRec { hash: 0x590417B30B283C70u64, model_off: 5036, model_len: 5, name_off: 5041, name_len: 11, cat: 13 },
    VehBaseRec { hash: 0x4788466D317AC90Cu64, model_off: 5052, model_len: 12, name_off: 5064, name_len: 4, cat: 13 },
    VehBaseRec { hash: 0xBACEFD457E065833u64, model_off: 5068, model_len: 7, name_off: 5075, name_len: 14, cat: 13 },
    VehBaseRec { hash: 0x32C29D59D28ACF7Au64, model_off: 5089, model_len: 4, name_off: 5093, name_len: 11, cat: 13 },
    VehBaseRec { hash: 0x786497C08FD081F8u64, model_off: 5104, model_len: 7, name_off: 5111, name_len: 13, cat: 13 },
    VehBaseRec { hash: 0x9B5FFA9D722EF2D7u64, model_off: 5124, model_len: 5, name_off: 5129, name_len: 12, cat: 13 },
    VehBaseRec { hash: 0x00408EADCA42BEF4u64, model_off: 5141, model_len: 6, name_off: 5147, name_len: 12, cat: 13 },
    VehBaseRec { hash: 0x1D607A69053F1E1Du64, model_off: 5159, model_len: 14, name_off: 5173, name_len: 15, cat: 13 },
    VehBaseRec { hash: 0x22E9AE3CD4DC5EFFu64, model_off: 5188, model_len: 8, name_off: 5196, name_len: 10, cat: 13 },
    VehBaseRec { hash: 0x5C11A6E01395A464u64, model_off: 5206, model_len: 5, name_off: 5211, name_len: 14, cat: 13 },
    VehBaseRec { hash: 0x59428F74A4FF74E6u64, model_off: 5225, model_len: 5, name_off: 5230, name_len: 12, cat: 13 },
    VehBaseRec { hash: 0xAF87F68524660D3Cu64, model_off: 5242, model_len: 6, name_off: 5248, name_len: 18, cat: 13 },
    VehBaseRec { hash: 0xEED924E131E0F119u64, model_off: 5266, model_len: 12, name_off: 5278, name_len: 14, cat: 13 },
    VehBaseRec { hash: 0x1894B0C683E7E218u64, model_off: 5292, model_len: 6, name_off: 5298, name_len: 13, cat: 13 },
    VehBaseRec { hash: 0x132AA45AE110FEDBu64, model_off: 5311, model_len: 6, name_off: 5317, name_len: 13, cat: 13 },
    VehBaseRec { hash: 0x2D3AD15FD56BCBC0u64, model_off: 5330, model_len: 7, name_off: 5337, name_len: 7, cat: 13 },
    VehBaseRec { hash: 0x13BE53D008CE965Fu64, model_off: 5344, model_len: 8, name_off: 5352, name_len: 15, cat: 13 },
    VehBaseRec { hash: 0x1D2791CEE56C976Bu64, model_off: 5367, model_len: 11, name_off: 5378, name_len: 11, cat: 14 },
    VehBaseRec { hash: 0x964E35F77D2E6F77u64, model_off: 5389, model_len: 7, name_off: 5396, name_len: 16, cat: 14 },
    VehBaseRec { hash: 0x27169B29EB40B641u64, model_off: 5412, model_len: 8, name_off: 5420, name_len: 16, cat: 14 },
    VehBaseRec { hash: 0x7261F9EAA39B720Eu64, model_off: 5436, model_len: 8, name_off: 5444, name_len: 19, cat: 14 },
    VehBaseRec { hash: 0xA71A14DE62ABC578u64, model_off: 5463, model_len: 10, name_off: 5473, name_len: 20, cat: 14 },
    VehBaseRec { hash: 0x1B71D2901009EB57u64, model_off: 5493, model_len: 11, name_off: 5504, name_len: 11, cat: 14 },
    VehBaseRec { hash: 0x82DB2B6C2C21A79Au64, model_off: 5515, model_len: 5, name_off: 5520, name_len: 16, cat: 14 },
    VehBaseRec { hash: 0xD1AC77F0E14DBC67u64, model_off: 5536, model_len: 7, name_off: 5543, name_len: 18, cat: 14 },
    VehBaseRec { hash: 0xA10BB1F7EDA7D841u64, model_off: 5561, model_len: 12, name_off: 5573, name_len: 14, cat: 15 },
    VehBaseRec { hash: 0x36D5B35F2DB4DECFu64, model_off: 5587, model_len: 7, name_off: 5594, name_len: 7, cat: 15 },
    VehBaseRec { hash: 0xAFBE251620DAF34Du64, model_off: 5601, model_len: 4, name_off: 5605, name_len: 12, cat: 15 },
    VehBaseRec { hash: 0xA44599A225B944EEu64, model_off: 5617, model_len: 6, name_off: 5623, name_len: 15, cat: 15 },
    VehBaseRec { hash: 0x01707A893E970344u64, model_off: 5638, model_len: 7, name_off: 5645, name_len: 13, cat: 15 },
    VehBaseRec { hash: 0x719E595BD68E4625u64, model_off: 5658, model_len: 3, name_off: 5661, name_len: 12, cat: 15 },
    VehBaseRec { hash: 0xC4B9356855245200u64, model_off: 5673, model_len: 4, name_off: 5677, name_len: 13, cat: 15 },
    VehBaseRec { hash: 0xF9C61F0E90752BEDu64, model_off: 5690, model_len: 7, name_off: 5697, name_len: 15, cat: 15 },
    VehBaseRec { hash: 0x67A1CBFE0ADDFD54u64, model_off: 5712, model_len: 8, name_off: 5720, name_len: 16, cat: 15 },
    VehBaseRec { hash: 0xE083106878133705u64, model_off: 5736, model_len: 6, name_off: 5742, name_len: 14, cat: 15 },
    VehBaseRec { hash: 0xA12D0ADFB58E0BC1u64, model_off: 5756, model_len: 6, name_off: 5762, name_len: 17, cat: 15 },
    VehBaseRec { hash: 0x3B0670BEA7102573u64, model_off: 5779, model_len: 9, name_off: 5788, name_len: 18, cat: 16 },
    VehBaseRec { hash: 0x4987C27AFC041E6Du64, model_off: 5806, model_len: 10, name_off: 5816, name_len: 20, cat: 16 },
    VehBaseRec { hash: 0x12AD0BECCB5DE87Cu64, model_off: 5836, model_len: 10, name_off: 5846, name_len: 12, cat: 16 },
    VehBaseRec { hash: 0x9F174535F0776A5Bu64, model_off: 5858, model_len: 9, name_off: 5867, name_len: 10, cat: 16 },
    VehBaseRec { hash: 0x58FC7079F9A30ABAu64, model_off: 5877, model_len: 6, name_off: 5883, name_len: 26, cat: 16 },
    VehBaseRec { hash: 0x0BB9FDEFC4BDE3DBu64, model_off: 5909, model_len: 4, name_off: 5913, name_len: 17, cat: 16 },
    VehBaseRec { hash: 0x3E44C05A19E2EBBDu64, model_off: 5930, model_len: 3, name_off: 5933, name_len: 11, cat: 17 },
    VehBaseRec { hash: 0x813B4B530E463889u64, model_off: 5944, model_len: 7, name_off: 5951, name_len: 15, cat: 17 },
    VehBaseRec { hash: 0x6C0088BE0B1440A1u64, model_off: 5966, model_len: 5, name_off: 5971, name_len: 19, cat: 17 },
    VehBaseRec { hash: 0x833F7939ECB6A4E3u64, model_off: 5990, model_len: 5, name_off: 5995, name_len: 18, cat: 17 },
    VehBaseRec { hash: 0x4F0A932DE35A0E73u64, model_off: 6013, model_len: 7, name_off: 6020, name_len: 15, cat: 17 },
    VehBaseRec { hash: 0x8BE72B3190F3264Eu64, model_off: 6035, model_len: 8, name_off: 6043, name_len: 19, cat: 17 },
    VehBaseRec { hash: 0xB1AABBE379E6C06Bu64, model_off: 6062, model_len: 6, name_off: 6068, name_len: 21, cat: 18 },
    VehBaseRec { hash: 0xDDEF8843112B2F92u64, model_off: 6089, model_len: 4, name_off: 6093, name_len: 14, cat: 18 },
    VehBaseRec { hash: 0xA2D98D0BFF75BABBu64, model_off: 6107, model_len: 6, name_off: 6113, name_len: 16, cat: 18 },
    VehBaseRec { hash: 0x449A8943A9DA8B26u64, model_off: 6129, model_len: 5, name_off: 6134, name_len: 14, cat: 18 },
    VehBaseRec { hash: 0x2E5F37F8732E594Fu64, model_off: 6148, model_len: 4, name_off: 6152, name_len: 13, cat: 18 },
    VehBaseRec { hash: 0xD9DFB2A33DCC6CD0u64, model_off: 6165, model_len: 6, name_off: 6171, name_len: 10, cat: 18 },
    VehBaseRec { hash: 0xEFA16C1FC306C197u64, model_off: 6181, model_len: 8, name_off: 6189, name_len: 26, cat: 18 },
    VehBaseRec { hash: 0xBD6121AD56729DC4u64, model_off: 6215, model_len: 8, name_off: 6223, name_len: 23, cat: 18 },
    VehBaseRec { hash: 0xDB4399E43A1C19DEu64, model_off: 6246, model_len: 9, name_off: 6255, name_len: 13, cat: 19 },
    VehBaseRec { hash: 0xF93024C990FA5BEEu64, model_off: 6268, model_len: 5, name_off: 6273, name_len: 10, cat: 19 },
    VehBaseRec { hash: 0xC5D7B9CD1CA9D5DEu64, model_off: 6283, model_len: 6, name_off: 6289, name_len: 15, cat: 19 },
    VehBaseRec { hash: 0x14A504B2366C4081u64, model_off: 6304, model_len: 4, name_off: 6308, name_len: 4, cat: 19 },
    VehBaseRec { hash: 0x1E24E10BAA8F013Au64, model_off: 6312, model_len: 8, name_off: 6320, name_len: 5, cat: 19 },
    VehBaseRec { hash: 0xA8E5B3B75595F855u64, model_off: 6325, model_len: 6, name_off: 6331, name_len: 14, cat: 19 },
    VehBaseRec { hash: 0xE335F1738A073FEBu64, model_off: 6345, model_len: 11, name_off: 6356, name_len: 16, cat: 19 },
    VehBaseRec { hash: 0x81641535832FBD74u64, model_off: 6372, model_len: 8, name_off: 6380, name_len: 14, cat: 19 },
    VehBaseRec { hash: 0xEEBAE6AD3830E800u64, model_off: 6394, model_len: 6, name_off: 6400, name_len: 20, cat: 20 },
    VehBaseRec { hash: 0x684A6B97B6B0AC27u64, model_off: 6420, model_len: 4, name_off: 6424, name_len: 12, cat: 20 },
    VehBaseRec { hash: 0x49BCB0CD2D5CEE43u64, model_off: 6436, model_len: 5, name_off: 6441, name_len: 17, cat: 20 },
    VehBaseRec { hash: 0x8FDCF2BD589C7CA0u64, model_off: 6458, model_len: 9, name_off: 6467, name_len: 16, cat: 20 },
    VehBaseRec { hash: 0xC38702A78B32861Bu64, model_off: 6483, model_len: 7, name_off: 6490, name_len: 13, cat: 20 },
    VehBaseRec { hash: 0xF5CCDB992CA0BFD0u64, model_off: 6503, model_len: 6, name_off: 6509, name_len: 10, cat: 21 },
    VehBaseRec { hash: 0x7859CDC26928CE2Du64, model_off: 6519, model_len: 5, name_off: 6524, name_len: 14, cat: 21 },
    VehBaseRec { hash: 0xB961DE72C18EDF77u64, model_off: 6538, model_len: 6, name_off: 6544, name_len: 18, cat: 21 },
    VehBaseRec { hash: 0xEF09B242B682B9A9u64, model_off: 6562, model_len: 12, name_off: 6574, name_len: 14, cat: 21 },
    VehBaseRec { hash: 0xB59FFDA014CF5C1Au64, model_off: 6588, model_len: 14, name_off: 6602, name_len: 16, cat: 21 },
    VehBaseRec { hash: 0xF3482F1C2BBA4F6Fu64, model_off: 6618, model_len: 12, name_off: 6630, name_len: 6, cat: 21 },
    VehBaseRec { hash: 0x61E7A0A5901B7F5Cu64, model_off: 6636, model_len: 6, name_off: 6642, name_len: 12, cat: 21 },
    VehBaseRec { hash: 0x87B4C6DC5B0F23AEu64, model_off: 6654, model_len: 7, name_off: 6661, name_len: 7, cat: 21 },
    VehBaseRec { hash: 0x93081C85322F5E40u64, model_off: 6668, model_len: 8, name_off: 6676, name_len: 8, cat: 21 },
    VehBaseRec { hash: 0x3F0D910B190DB6FCu64, model_off: 6684, model_len: 8, name_off: 6692, name_len: 21, cat: 21 },
    VehBaseRec { hash: 0x384976E3228FB145u64, model_off: 6713, model_len: 8, name_off: 6721, name_len: 27, cat: 21 },
    VehBaseRec { hash: 0x36A5593334CF0B3Au64, model_off: 6748, model_len: 11, name_off: 6759, name_len: 12, cat: 22 },
    VehBaseRec { hash: 0x1D8B67FC5923E749u64, model_off: 6771, model_len: 14, name_off: 6785, name_len: 15, cat: 22 },
    VehBaseRec { hash: 0xE629C6719A92536Fu64, model_off: 6800, model_len: 12, name_off: 6812, name_len: 13, cat: 22 },
    VehBaseRec { hash: 0x2E6077A8514A5F6Cu64, model_off: 6825, model_len: 11, name_off: 6836, name_len: 12, cat: 22 },
    VehBaseRec { hash: 0x812159B63354BDF5u64, model_off: 6848, model_len: 13, name_off: 6861, name_len: 14, cat: 22 },
    VehBaseRec { hash: 0x95419D130DB9CFC8u64, model_off: 6875, model_len: 15, name_off: 6890, name_len: 15, cat: 22 },
    VehBaseRec { hash: 0x5206C866C9A12887u64, model_off: 6905, model_len: 15, name_off: 6890, name_len: 15, cat: 22 },
    VehBaseRec { hash: 0xC6046E50D9AAB079u64, model_off: 6920, model_len: 13, name_off: 6933, name_len: 12, cat: 22 },
    VehBaseRec { hash: 0xB237161F01B3A9ADu64, model_off: 6945, model_len: 13, name_off: 6933, name_len: 12, cat: 22 },
    VehBaseRec { hash: 0x3D4C96A3B2BD14FEu64, model_off: 6958, model_len: 13, name_off: 6933, name_len: 12, cat: 22 },
    VehBaseRec { hash: 0x5E5E5958D4AD69D2u64, model_off: 6971, model_len: 13, name_off: 6933, name_len: 12, cat: 22 },
    VehBaseRec { hash: 0xE9C20F736C4ECA84u64, model_off: 6984, model_len: 13, name_off: 6933, name_len: 12, cat: 22 },
    VehBaseRec { hash: 0x8AB3B730A31FA764u64, model_off: 6997, model_len: 10, name_off: 7007, name_len: 7, cat: 22 },
    VehBaseRec { hash: 0x1AE7FB9402B19C09u64, model_off: 7014, model_len: 10, name_off: 7007, name_len: 7, cat: 22 },
    VehBaseRec { hash: 0xC7D11853C8F8DDBDu64, model_off: 7024, model_len: 11, name_off: 7007, name_len: 7, cat: 22 },
    VehBaseRec { hash: 0x4B07DB8965F39AB4u64, model_off: 7035, model_len: 11, name_off: 7007, name_len: 7, cat: 22 },
    VehBaseRec { hash: 0x482842F930E9CB85u64, model_off: 7046, model_len: 16, name_off: 7007, name_len: 7, cat: 22 },
    VehBaseRec { hash: 0x524EE43F28963650u64, model_off: 7062, model_len: 16, name_off: 7078, name_len: 17, cat: 22 },
    VehBaseRec { hash: 0xDB8CB92A4CBA3353u64, model_off: 7095, model_len: 14, name_off: 7007, name_len: 7, cat: 22 },
    VehBaseRec { hash: 0x590D9A862B150F3Bu64, model_off: 7109, model_len: 16, name_off: 7007, name_len: 7, cat: 22 },
    VehBaseRec { hash: 0xDDAEB6DEB3F0CBDAu64, model_off: 7125, model_len: 16, name_off: 7007, name_len: 7, cat: 22 },
    VehBaseRec { hash: 0xFE29572E616C25ADu64, model_off: 7141, model_len: 8, name_off: 7149, name_len: 8, cat: 22 },
    VehBaseRec { hash: 0x7D26ACDBD3BCB481u64, model_off: 7157, model_len: 12, name_off: 7007, name_len: 7, cat: 22 },
    VehBaseRec { hash: 0xFD51227D82ADB62Fu64, model_off: 7169, model_len: 13, name_off: 7007, name_len: 7, cat: 22 },
    VehBaseRec { hash: 0x8FFF5E427EB5B1CEu64, model_off: 7182, model_len: 10, name_off: 7007, name_len: 7, cat: 22 },
    VehBaseRec { hash: 0x8970C692A0DAE75Cu64, model_off: 7192, model_len: 11, name_off: 7007, name_len: 7, cat: 22 },
    VehBaseRec { hash: 0x15A062E3FD993486u64, model_off: 7203, model_len: 11, name_off: 7007, name_len: 7, cat: 22 },
    VehBaseRec { hash: 0x7B4E1D9F1CB85552u64, model_off: 7214, model_len: 12, name_off: 7226, name_len: 13, cat: 22 },
    VehBaseRec { hash: 0x9C1EF98E53D915CFu64, model_off: 7239, model_len: 7, name_off: 7246, name_len: 11, cat: 23 },
    VehBaseRec { hash: 0x9D6CE81487AAFE39u64, model_off: 7257, model_len: 10, name_off: 7267, name_len: 11, cat: 23 },
    VehBaseRec { hash: 0x64784D26585B4C19u64, model_off: 7278, model_len: 12, name_off: 7290, name_len: 13, cat: 23 },
    VehBaseRec { hash: 0xFC6D3606FCE5C4B4u64, model_off: 7303, model_len: 9, name_off: 7312, name_len: 9, cat: 23 },
    VehBaseRec { hash: 0x0D9CA116D9C1B64Au64, model_off: 7321, model_len: 11, name_off: 7332, name_len: 10, cat: 23 },
    VehBaseRec { hash: 0xDDED95FD84DEC483u64, model_off: 7342, model_len: 9, name_off: 7351, name_len: 6, cat: 23 },
    VehBaseRec { hash: 0xB93E52D4DD9036FFu64, model_off: 7357, model_len: 5, name_off: 7362, name_len: 7, cat: 23 },
    VehBaseRec { hash: 0x2B33B0680B745963u64, model_off: 7369, model_len: 9, name_off: 7378, name_len: 6, cat: 23 },
    VehBaseRec { hash: 0x04183F18C5BB63B7u64, model_off: 7384, model_len: 8, name_off: 7392, name_len: 22, cat: 24 },
    VehBaseRec { hash: 0x8B94586263CA99C1u64, model_off: 7414, model_len: 9, name_off: 7423, name_len: 23, cat: 24 },
];

pub static VEH_PRESETS: [VehPresetRec; 80] = [
    VehPresetRec { base_hash: 0x96F79E5E3405B7E9u64, preset_hash: 0x5D4BA9DEu32, name_off: 7446, name_len: 33, model_off: 325, model_len: 9, cat: 1, is_psm: 0 },
    VehPresetRec { base_hash: 0x96F79E5E3405B7E9u64, preset_hash: 0x2ADF61F5u32, name_off: 7479, name_len: 33, model_off: 325, model_len: 9, cat: 1, is_psm: 0 },
    VehPresetRec { base_hash: 0xC5DFEB180225A12Au64, preset_hash: 0x015C91B5u32, name_off: 7512, name_len: 28, model_off: 75, model_len: 8, cat: 0, is_psm: 0 },
    VehPresetRec { base_hash: 0xC5DFEB180225A12Au64, preset_hash: 0x62E1CF09u32, name_off: 7540, name_len: 28, model_off: 75, model_len: 8, cat: 0, is_psm: 0 },
    VehPresetRec { base_hash: 0xC5DFEB180225A12Au64, preset_hash: 0x691E2C3Bu32, name_off: 7568, name_len: 24, model_off: 75, model_len: 8, cat: 0, is_psm: 0 },
    VehPresetRec { base_hash: 0xBD6121AD56729DC4u64, preset_hash: 0x526BC3A0u32, name_off: 7592, name_len: 21, model_off: 6215, model_len: 8, cat: 18, is_psm: 0 },
    VehPresetRec { base_hash: 0xB8A9409BD69C586Cu64, preset_hash: 0x07A85E2Cu32, name_off: 7613, name_len: 30, model_off: 4656, model_len: 8, cat: 12, is_psm: 0 },
    VehPresetRec { base_hash: 0x3B0670BEA7102573u64, preset_hash: 0x7F996E99u32, name_off: 7643, name_len: 20, model_off: 5779, model_len: 9, cat: 16, is_psm: 1 },
    VehPresetRec { base_hash: 0x3B0670BEA7102573u64, preset_hash: 0xEAADF9E2u32, name_off: 7663, name_len: 20, model_off: 5779, model_len: 9, cat: 16, is_psm: 1 },
    VehPresetRec { base_hash: 0x3B0670BEA7102573u64, preset_hash: 0x2AB73B9Fu32, name_off: 7683, name_len: 20, model_off: 5779, model_len: 9, cat: 16, is_psm: 1 },
    VehPresetRec { base_hash: 0x3B0670BEA7102573u64, preset_hash: 0xD23AC207u32, name_off: 7703, name_len: 20, model_off: 5779, model_len: 9, cat: 16, is_psm: 1 },
    VehPresetRec { base_hash: 0x3B0670BEA7102573u64, preset_hash: 0x92E0E465u32, name_off: 7723, name_len: 20, model_off: 5779, model_len: 9, cat: 16, is_psm: 1 },
    VehPresetRec { base_hash: 0x3B0670BEA7102573u64, preset_hash: 0x6E1A9B59u32, name_off: 7743, name_len: 20, model_off: 5779, model_len: 9, cat: 16, is_psm: 1 },
    VehPresetRec { base_hash: 0x4987C27AFC041E6Du64, preset_hash: 0xFA358EC9u32, name_off: 7763, name_len: 32, model_off: 5806, model_len: 10, cat: 16, is_psm: 1 },
    VehPresetRec { base_hash: 0x3E44C05A19E2EBBDu64, preset_hash: 0xC1445B20u32, name_off: 7795, name_len: 10, model_off: 5930, model_len: 3, cat: 16, is_psm: 1 },
    VehPresetRec { base_hash: 0x090032E09079F6FEu64, preset_hash: 0x272B583Fu32, name_off: 7805, name_len: 19, model_off: 3392, model_len: 9, cat: 16, is_psm: 1 },
    VehPresetRec { base_hash: 0x090032E09079F6FEu64, preset_hash: 0x916E4C03u32, name_off: 7824, name_len: 19, model_off: 3392, model_len: 9, cat: 16, is_psm: 1 },
    VehPresetRec { base_hash: 0xFDA9BEA1D416F987u64, preset_hash: 0x825481B7u32, name_off: 7843, name_len: 12, model_off: 3002, model_len: 5, cat: 16, is_psm: 1 },
    VehPresetRec { base_hash: 0x813B4B530E463889u64, preset_hash: 0x86A3B6EDu32, name_off: 7855, name_len: 14, model_off: 5944, model_len: 7, cat: 16, is_psm: 1 },
    VehPresetRec { base_hash: 0x4A107770FE63D53Au64, preset_hash: 0x1FD2CC6Cu32, name_off: 7869, name_len: 21, model_off: 1146, model_len: 7, cat: 16, is_psm: 1 },
    VehPresetRec { base_hash: 0x006FB8715D528CAEu64, preset_hash: 0x845C4327u32, name_off: 7890, name_len: 16, model_off: 1172, model_len: 8, cat: 16, is_psm: 1 },
    VehPresetRec { base_hash: 0x006FB8715D528CAEu64, preset_hash: 0x84F29776u32, name_off: 7906, name_len: 16, model_off: 1172, model_len: 8, cat: 16, is_psm: 1 },
    VehPresetRec { base_hash: 0x006FB8715D528CAEu64, preset_hash: 0x6FCFC207u32, name_off: 7922, name_len: 16, model_off: 1172, model_len: 8, cat: 16, is_psm: 1 },
    VehPresetRec { base_hash: 0x964E35F77D2E6F77u64, preset_hash: 0xFB5578D8u32, name_off: 7938, name_len: 16, model_off: 5389, model_len: 7, cat: 16, is_psm: 1 },
    VehPresetRec { base_hash: 0x964E35F77D2E6F77u64, preset_hash: 0xE1681937u32, name_off: 7954, name_len: 16, model_off: 5389, model_len: 7, cat: 16, is_psm: 1 },
    VehPresetRec { base_hash: 0x964E35F77D2E6F77u64, preset_hash: 0xA9D7B3AFu32, name_off: 7970, name_len: 16, model_off: 5389, model_len: 7, cat: 16, is_psm: 1 },
    VehPresetRec { base_hash: 0x964E35F77D2E6F77u64, preset_hash: 0xEDACB07Bu32, name_off: 7986, name_len: 16, model_off: 5389, model_len: 7, cat: 16, is_psm: 1 },
    VehPresetRec { base_hash: 0x964E35F77D2E6F77u64, preset_hash: 0x5630C72Cu32, name_off: 8002, name_len: 16, model_off: 5389, model_len: 7, cat: 16, is_psm: 1 },
    VehPresetRec { base_hash: 0x12AD0BECCB5DE87Cu64, preset_hash: 0xC2198D73u32, name_off: 8018, name_len: 14, model_off: 5836, model_len: 10, cat: 16, is_psm: 1 },
    VehPresetRec { base_hash: 0x12AD0BECCB5DE87Cu64, preset_hash: 0x34F77311u32, name_off: 8032, name_len: 14, model_off: 5836, model_len: 10, cat: 16, is_psm: 1 },
    VehPresetRec { base_hash: 0x12AD0BECCB5DE87Cu64, preset_hash: 0x1F83156Bu32, name_off: 8046, name_len: 14, model_off: 5836, model_len: 10, cat: 16, is_psm: 1 },
    VehPresetRec { base_hash: 0x12AD0BECCB5DE87Cu64, preset_hash: 0x5EE19C45u32, name_off: 8060, name_len: 14, model_off: 5836, model_len: 10, cat: 16, is_psm: 1 },
    VehPresetRec { base_hash: 0x96F79E5E3405B7E9u64, preset_hash: 0x5E3E0034u32, name_off: 8074, name_len: 15, model_off: 325, model_len: 9, cat: 16, is_psm: 1 },
    VehPresetRec { base_hash: 0xCA0D7CD291657C2Au64, preset_hash: 0x157486C9u32, name_off: 8089, name_len: 11, model_off: 4871, model_len: 6, cat: 16, is_psm: 1 },
    VehPresetRec { base_hash: 0x1E4C5B339626C217u64, preset_hash: 0x087D0BC4u32, name_off: 8100, name_len: 17, model_off: 1393, model_len: 9, cat: 16, is_psm: 1 },
    VehPresetRec { base_hash: 0x1E4C5B339626C217u64, preset_hash: 0x829DF565u32, name_off: 8117, name_len: 17, model_off: 1393, model_len: 9, cat: 16, is_psm: 1 },
    VehPresetRec { base_hash: 0x1226EFAFEE3CCE80u64, preset_hash: 0xF6263CCAu32, name_off: 8134, name_len: 14, model_off: 2630, model_len: 7, cat: 16, is_psm: 1 },
    VehPresetRec { base_hash: 0xEAA63C6E490A96D5u64, preset_hash: 0x09BB8533u32, name_off: 8148, name_len: 26, model_off: 2653, model_len: 13, cat: 16, is_psm: 1 },
    VehPresetRec { base_hash: 0x0969E976D376E60Bu64, preset_hash: 0x82D4A58Cu32, name_off: 8174, name_len: 18, model_off: 2741, model_len: 12, cat: 16, is_psm: 1 },
    VehPresetRec { base_hash: 0xE72C86983FEF4C16u64, preset_hash: 0x25A217E7u32, name_off: 8192, name_len: 16, model_off: 2382, model_len: 7, cat: 16, is_psm: 1 },
    VehPresetRec { base_hash: 0xE72C86983FEF4C16u64, preset_hash: 0xFEB8CA15u32, name_off: 8208, name_len: 16, model_off: 2382, model_len: 7, cat: 16, is_psm: 1 },
    VehPresetRec { base_hash: 0xE72C86983FEF4C16u64, preset_hash: 0xF8C7DE61u32, name_off: 8224, name_len: 16, model_off: 2382, model_len: 7, cat: 16, is_psm: 1 },
    VehPresetRec { base_hash: 0xE72C86983FEF4C16u64, preset_hash: 0xA8CE1EF9u32, name_off: 8240, name_len: 16, model_off: 2382, model_len: 7, cat: 16, is_psm: 1 },
    VehPresetRec { base_hash: 0xE72C86983FEF4C16u64, preset_hash: 0x8FAD92A8u32, name_off: 8256, name_len: 16, model_off: 2382, model_len: 7, cat: 16, is_psm: 1 },
    VehPresetRec { base_hash: 0xE72C86983FEF4C16u64, preset_hash: 0xAA183385u32, name_off: 8272, name_len: 16, model_off: 2382, model_len: 7, cat: 16, is_psm: 1 },
    VehPresetRec { base_hash: 0x4788466D317AC90Cu64, preset_hash: 0x283E04D0u32, name_off: 8288, name_len: 19, model_off: 5052, model_len: 12, cat: 16, is_psm: 1 },
    VehPresetRec { base_hash: 0xAB8A9425D879B1C4u64, preset_hash: 0xB6213FB3u32, name_off: 8307, name_len: 15, model_off: 2791, model_len: 8, cat: 16, is_psm: 1 },
    VehPresetRec { base_hash: 0x58FC7079F9A30ABAu64, preset_hash: 0xEEC56AEBu32, name_off: 8322, name_len: 17, model_off: 5877, model_len: 6, cat: 16, is_psm: 1 },
    VehPresetRec { base_hash: 0x58FC7079F9A30ABAu64, preset_hash: 0x78E2871Eu32, name_off: 8339, name_len: 17, model_off: 5877, model_len: 6, cat: 16, is_psm: 1 },
    VehPresetRec { base_hash: 0x58FC7079F9A30ABAu64, preset_hash: 0xFE2FBD2Cu32, name_off: 8356, name_len: 17, model_off: 5877, model_len: 6, cat: 16, is_psm: 1 },
    VehPresetRec { base_hash: 0x58FC7079F9A30ABAu64, preset_hash: 0x6C9538C4u32, name_off: 8373, name_len: 17, model_off: 5877, model_len: 6, cat: 16, is_psm: 1 },
    VehPresetRec { base_hash: 0x58FC7079F9A30ABAu64, preset_hash: 0x3F2F2C27u32, name_off: 8390, name_len: 17, model_off: 5877, model_len: 6, cat: 16, is_psm: 1 },
    VehPresetRec { base_hash: 0x58FC7079F9A30ABAu64, preset_hash: 0x1C273A58u32, name_off: 8407, name_len: 17, model_off: 5877, model_len: 6, cat: 16, is_psm: 1 },
    VehPresetRec { base_hash: 0x58FC7079F9A30ABAu64, preset_hash: 0x54AE2B65u32, name_off: 8424, name_len: 17, model_off: 5877, model_len: 6, cat: 16, is_psm: 1 },
    VehPresetRec { base_hash: 0x58FC7079F9A30ABAu64, preset_hash: 0x22DBC7C1u32, name_off: 8441, name_len: 17, model_off: 5877, model_len: 6, cat: 16, is_psm: 1 },
    VehPresetRec { base_hash: 0x58FC7079F9A30ABAu64, preset_hash: 0x91367D67u32, name_off: 8458, name_len: 17, model_off: 5877, model_len: 6, cat: 16, is_psm: 1 },
    VehPresetRec { base_hash: 0x58FC7079F9A30ABAu64, preset_hash: 0x5582EBC7u32, name_off: 8475, name_len: 18, model_off: 5877, model_len: 6, cat: 16, is_psm: 1 },
    VehPresetRec { base_hash: 0x9B5FFA9D722EF2D7u64, preset_hash: 0xAD63973Au32, name_off: 8493, name_len: 12, model_off: 5124, model_len: 5, cat: 16, is_psm: 1 },
    VehPresetRec { base_hash: 0x0BB9FDEFC4BDE3DBu64, preset_hash: 0x0948AC66u32, name_off: 8505, name_len: 13, model_off: 5909, model_len: 4, cat: 16, is_psm: 1 },
    VehPresetRec { base_hash: 0x0BB9FDEFC4BDE3DBu64, preset_hash: 0x178648E1u32, name_off: 8518, name_len: 13, model_off: 5909, model_len: 4, cat: 16, is_psm: 1 },
    VehPresetRec { base_hash: 0x0BB9FDEFC4BDE3DBu64, preset_hash: 0x07EC61DCu32, name_off: 8531, name_len: 13, model_off: 5909, model_len: 4, cat: 16, is_psm: 1 },
    VehPresetRec { base_hash: 0x0BB9FDEFC4BDE3DBu64, preset_hash: 0x3675F43Au32, name_off: 8544, name_len: 28, model_off: 5909, model_len: 4, cat: 16, is_psm: 1 },
    VehPresetRec { base_hash: 0x0BB9FDEFC4BDE3DBu64, preset_hash: 0xC727EE13u32, name_off: 8572, name_len: 28, model_off: 5909, model_len: 4, cat: 16, is_psm: 1 },
    VehPresetRec { base_hash: 0xBF0A70C52349C98Fu64, preset_hash: 0x8BDE041Cu32, name_off: 8600, name_len: 19, model_off: 2238, model_len: 9, cat: 16, is_psm: 1 },
    VehPresetRec { base_hash: 0xBF0A70C52349C98Fu64, preset_hash: 0x2CA274DEu32, name_off: 8619, name_len: 19, model_off: 2238, model_len: 9, cat: 16, is_psm: 1 },
    VehPresetRec { base_hash: 0xBF0A70C52349C98Fu64, preset_hash: 0x7F8AE636u32, name_off: 8638, name_len: 19, model_off: 2238, model_len: 9, cat: 16, is_psm: 1 },
    VehPresetRec { base_hash: 0xBF0A70C52349C98Fu64, preset_hash: 0xD75192A7u32, name_off: 8657, name_len: 19, model_off: 2238, model_len: 9, cat: 16, is_psm: 1 },
    VehPresetRec { base_hash: 0xC5DFEB180225A12Au64, preset_hash: 0xAA5C6802u32, name_off: 8676, name_len: 15, model_off: 75, model_len: 8, cat: 16, is_psm: 1 },
    VehPresetRec { base_hash: 0x4B82320CC5293143u64, preset_hash: 0xB129588Au32, name_off: 8691, name_len: 12, model_off: 3332, model_len: 5, cat: 16, is_psm: 1 },
    VehPresetRec { base_hash: 0x4F973E5E23201EB3u64, preset_hash: 0x17F1455Eu32, name_off: 8703, name_len: 18, model_off: 2840, model_len: 8, cat: 17, is_psm: 1 },
    VehPresetRec { base_hash: 0x4F973E5E23201EB3u64, preset_hash: 0x72D8A125u32, name_off: 8721, name_len: 18, model_off: 2840, model_len: 8, cat: 17, is_psm: 1 },
    VehPresetRec { base_hash: 0x4F973E5E23201EB3u64, preset_hash: 0x97AB04DBu32, name_off: 8739, name_len: 18, model_off: 2840, model_len: 8, cat: 17, is_psm: 1 },
    VehPresetRec { base_hash: 0x4F973E5E23201EB3u64, preset_hash: 0x177A4C8Au32, name_off: 8757, name_len: 18, model_off: 2840, model_len: 8, cat: 17, is_psm: 1 },
    VehPresetRec { base_hash: 0x684A6B97B6B0AC27u64, preset_hash: 0x36F0ACD4u32, name_off: 8775, name_len: 24, model_off: 6420, model_len: 4, cat: 20, is_psm: 1 },
    VehPresetRec { base_hash: 0xAFB9906D03F76A66u64, preset_hash: 0x1E3584FFu32, name_off: 8799, name_len: 12, model_off: 3974, model_len: 7, cat: 20, is_psm: 1 },
    VehPresetRec { base_hash: 0xD9DFB2A33DCC6CD0u64, preset_hash: 0xDC734F41u32, name_off: 8811, name_len: 22, model_off: 6165, model_len: 6, cat: 20, is_psm: 1 },
    VehPresetRec { base_hash: 0xBF0A70C52349C98Fu64, preset_hash: 0x56C55834u32, name_off: 8833, name_len: 17, model_off: 2238, model_len: 9, cat: 20, is_psm: 1 },
    VehPresetRec { base_hash: 0xBF0A70C52349C98Fu64, preset_hash: 0x9B0D3072u32, name_off: 8850, name_len: 17, model_off: 2238, model_len: 9, cat: 20, is_psm: 1 },
    VehPresetRec { base_hash: 0xBF0A70C52349C98Fu64, preset_hash: 0x6A501E37u32, name_off: 8867, name_len: 17, model_off: 2238, model_len: 9, cat: 20, is_psm: 1 },
    VehPresetRec { base_hash: 0x4B82320CC5293143u64, preset_hash: 0xD7248959u32, name_off: 8884, name_len: 15, model_off: 3332, model_len: 5, cat: 20, is_psm: 1 },
];
