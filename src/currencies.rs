// Generated from the CLDR fixture by `cargo run --example gen_currency_names`.
// Do not edit by hand: change the fixture or the generator and run it again.
//
// Source: CLDR en currency names, currency data and territory names
//   https://raw.githubusercontent.com/unicode-org/cldr-json/main/cldr-json/cldr-numbers-full/main/en/currencies.json
//   sha256 50c29c39b6d54444e2e0e72245c22e75ff567d85060da9a531e3590aa4064f66
//   https://raw.githubusercontent.com/unicode-org/cldr-json/main/cldr-json/cldr-core/supplemental/currencyData.json
//   sha256 c187138fb1a91508056924caa7e11a63d4d579c2f34176949afa817f7ed63715
//   https://raw.githubusercontent.com/unicode-org/cldr-json/main/cldr-json/cldr-localenames-full/main/en/territories.json
//   sha256 1326fb3bcdf8b8cf63df73ea02ea7f8bf7a8362cbb60bd12bcdb53f3ad22bf04
// Countries are ordered with the currency's main issuer first.

/// One currency: its English name and the places that use it, main issuer first.
pub struct Currency {
    pub code: &'static str,
    pub name: &'static str,
    pub countries: &'static [&'static str],
}

/// Every currency CLDR names in English, sorted by code.
const TABLE: &[Currency] = &[
    Currency { code: "ADP", name: "Andorran Peseta", countries: &["Andorra"] },
    Currency { code: "AED", name: "United Arab Emirates Dirham", countries: &["United Arab Emirates"] },
    Currency { code: "AFA", name: "Afghan Afghani (1927–2002)", countries: &["Afghanistan"] },
    Currency { code: "AFN", name: "Afghan Afghani", countries: &["Afghanistan"] },
    Currency { code: "ALK", name: "Albanian Lek (1946–1965)", countries: &["Albania"] },
    Currency { code: "ALL", name: "Albanian Lek", countries: &["Albania"] },
    Currency { code: "AMD", name: "Armenian Dram", countries: &["Armenia"] },
    Currency { code: "ANG", name: "Netherlands Antillean Guilder", countries: &["Aruba", "Caribbean Netherlands", "Curaçao", "Sint Maarten"] },
    Currency { code: "AOA", name: "Angolan Kwanza", countries: &["Angola"] },
    Currency { code: "AOK", name: "Angolan Kwanza (1977–1991)", countries: &["Angola"] },
    Currency { code: "AON", name: "Angolan New Kwanza (1990–2000)", countries: &["Angola"] },
    Currency { code: "AOR", name: "Angolan Readjusted Kwanza (1995–1999)", countries: &["Angola"] },
    Currency { code: "ARA", name: "Argentine Austral", countries: &["Argentina"] },
    Currency { code: "ARL", name: "Argentine Peso Ley (1970–1983)", countries: &["Argentina"] },
    Currency { code: "ARM", name: "Argentine Peso (1881–1970)", countries: &["Argentina"] },
    Currency { code: "ARP", name: "Argentine Peso (1983–1985)", countries: &["Argentina"] },
    Currency { code: "ARS", name: "Argentine Peso", countries: &["Argentina"] },
    Currency { code: "ATS", name: "Austrian Schilling", countries: &["Austria"] },
    Currency { code: "AUD", name: "Australian Dollar", countries: &["Australia", "Christmas Island", "Cocos (Keeling) Islands", "Heard Island & McDonald Islands", "Kiribati", "Nauru", "Norfolk Island", "Tuvalu"] },
    Currency { code: "AWG", name: "Aruban Florin", countries: &["Aruba"] },
    Currency { code: "AZM", name: "Azerbaijani Manat (1993–2006)", countries: &["Azerbaijan"] },
    Currency { code: "AZN", name: "Azerbaijani Manat", countries: &["Azerbaijan"] },
    Currency { code: "BAD", name: "Bosnia-Herzegovina Dinar (1992–1994)", countries: &["Bosnia & Herzegovina"] },
    Currency { code: "BAM", name: "Bosnia-Herzegovina Convertible Mark", countries: &["Bosnia & Herzegovina"] },
    Currency { code: "BAN", name: "Bosnia-Herzegovina New Dinar (1994–1997)", countries: &["Bosnia & Herzegovina"] },
    Currency { code: "BBD", name: "Barbadian Dollar", countries: &["Barbados"] },
    Currency { code: "BDT", name: "Bangladeshi Taka", countries: &["Bangladesh"] },
    Currency { code: "BEC", name: "Belgian Franc (convertible)", countries: &[] },
    Currency { code: "BEF", name: "Belgian Franc", countries: &["Belgium"] },
    Currency { code: "BEL", name: "Belgian Franc (financial)", countries: &[] },
    Currency { code: "BGL", name: "Bulgarian Hard Lev", countries: &["Bulgaria"] },
    Currency { code: "BGM", name: "Bulgarian Socialist Lev", countries: &["Bulgaria"] },
    Currency { code: "BGN", name: "Bulgarian Lev", countries: &["Bulgaria"] },
    Currency { code: "BGO", name: "Bulgarian Lev (1879–1952)", countries: &["Bulgaria"] },
    Currency { code: "BHD", name: "Bahraini Dinar", countries: &["Bahrain"] },
    Currency { code: "BIF", name: "Burundian Franc", countries: &["Burundi"] },
    Currency { code: "BMD", name: "Bermudan Dollar", countries: &["Bermuda"] },
    Currency { code: "BND", name: "Brunei Dollar", countries: &["Brunei"] },
    Currency { code: "BOB", name: "Bolivian Boliviano", countries: &["Bolivia"] },
    Currency { code: "BOL", name: "Bolivian Boliviano (1863–1963)", countries: &["Bolivia"] },
    Currency { code: "BOP", name: "Bolivian Peso", countries: &["Bolivia"] },
    Currency { code: "BOV", name: "Bolivian Mvdol", countries: &[] },
    Currency { code: "BRB", name: "Brazilian New Cruzeiro (1967–1986)", countries: &["Brazil"] },
    Currency { code: "BRC", name: "Brazilian Cruzado (1986–1989)", countries: &["Brazil"] },
    Currency { code: "BRE", name: "Brazilian Cruzeiro (1990–1993)", countries: &["Brazil"] },
    Currency { code: "BRL", name: "Brazilian Real", countries: &["Brazil"] },
    Currency { code: "BRN", name: "Brazilian New Cruzado (1989–1990)", countries: &["Brazil"] },
    Currency { code: "BRR", name: "Brazilian Cruzeiro (1993–1994)", countries: &["Brazil"] },
    Currency { code: "BRZ", name: "Brazilian Cruzeiro (1942–1967)", countries: &["Brazil"] },
    Currency { code: "BSD", name: "Bahamian Dollar", countries: &["Bahamas"] },
    Currency { code: "BTN", name: "Bhutanese Ngultrum", countries: &["Bhutan"] },
    Currency { code: "BUK", name: "Burmese Kyat", countries: &["Myanmar (Burma)"] },
    Currency { code: "BWP", name: "Botswanan Pula", countries: &["Botswana"] },
    Currency { code: "BYB", name: "Belarusian Ruble (1994–1999)", countries: &["Belarus"] },
    Currency { code: "BYN", name: "Belarusian Ruble", countries: &["Belarus"] },
    Currency { code: "BYR", name: "Belarusian Ruble (2000–2016)", countries: &["Belarus"] },
    Currency { code: "BZD", name: "Belize Dollar", countries: &["Belize"] },
    Currency { code: "CAD", name: "Canadian Dollar", countries: &["Canada"] },
    Currency { code: "CDF", name: "Congolese Franc", countries: &["Congo - Kinshasa"] },
    Currency { code: "CHE", name: "WIR Euro", countries: &[] },
    Currency { code: "CHF", name: "Swiss Franc", countries: &["Switzerland", "Liechtenstein"] },
    Currency { code: "CHW", name: "WIR Franc", countries: &[] },
    Currency { code: "CLE", name: "Chilean Escudo", countries: &["Chile"] },
    Currency { code: "CLF", name: "Chilean Unit of Account (UF)", countries: &[] },
    Currency { code: "CLP", name: "Chilean Peso", countries: &["Chile"] },
    Currency { code: "CNH", name: "Chinese Yuan (offshore)", countries: &[] },
    Currency { code: "CNY", name: "Chinese Yuan", countries: &["China"] },
    Currency { code: "COP", name: "Colombian Peso", countries: &["Colombia"] },
    Currency { code: "COU", name: "Colombian Real Value Unit", countries: &[] },
    Currency { code: "CRC", name: "Costa Rican Colón", countries: &["Costa Rica"] },
    Currency { code: "CSD", name: "Serbian Dinar (2002–2006)", countries: &["Serbia"] },
    Currency { code: "CSK", name: "Czechoslovak Hard Koruna", countries: &["Czechia", "Slovakia"] },
    Currency { code: "CUC", name: "Cuban Convertible Peso", countries: &["Cuba"] },
    Currency { code: "CUP", name: "Cuban Peso", countries: &["Cuba"] },
    Currency { code: "CVE", name: "Cape Verdean Escudo", countries: &["Cape Verde"] },
    Currency { code: "CYP", name: "Cypriot Pound", countries: &["Cyprus"] },
    Currency { code: "CZK", name: "Czech Koruna", countries: &["Czechia"] },
    Currency { code: "DDM", name: "East German Mark", countries: &[] },
    Currency { code: "DEM", name: "German Mark", countries: &["Germany", "Kosovo", "Montenegro"] },
    Currency { code: "DJF", name: "Djiboutian Franc", countries: &["Djibouti"] },
    Currency { code: "DKK", name: "Danish Krone", countries: &["Denmark", "Faroe Islands", "Greenland"] },
    Currency { code: "DOP", name: "Dominican Peso", countries: &["Dominican Republic"] },
    Currency { code: "DZD", name: "Algerian Dinar", countries: &["Algeria"] },
    Currency { code: "ECS", name: "Ecuadorian Sucre", countries: &["Ecuador"] },
    Currency { code: "ECV", name: "Ecuadorian Unit of Constant Value", countries: &[] },
    Currency { code: "EEK", name: "Estonian Kroon", countries: &["Estonia"] },
    Currency { code: "EGP", name: "Egyptian Pound", countries: &["Egypt"] },
    Currency { code: "ERN", name: "Eritrean Nakfa", countries: &["Eritrea"] },
    Currency { code: "ESA", name: "Spanish Peseta (A account)", countries: &[] },
    Currency { code: "ESB", name: "Spanish Peseta (convertible account)", countries: &[] },
    Currency { code: "ESP", name: "Spanish Peseta", countries: &["Andorra", "Puerto Rico", "Spain"] },
    Currency { code: "ETB", name: "Ethiopian Birr", countries: &["Ethiopia"] },
    Currency { code: "EUR", name: "Euro", countries: &["European Union", "Åland Islands", "Andorra", "Austria", "Belgium", "Bulgaria", "Canary Islands", "Ceuta & Melilla", "Croatia", "Cyprus", "Estonia", "Finland", "France", "French Guiana", "French Southern and Antarctic Lands", "Germany", "Greece", "Guadeloupe", "Ireland", "Italy", "Kosovo", "Latvia", "Lithuania", "Luxembourg", "Malta", "Martinique", "Mayotte", "Monaco", "Montenegro", "Netherlands", "Portugal", "Réunion", "San Marino", "Slovakia", "Slovenia", "Spain", "St. Barthélemy", "St. Martin", "St. Pierre & Miquelon", "Vatican City"] },
    Currency { code: "FIM", name: "Finnish Markka", countries: &["Finland"] },
    Currency { code: "FJD", name: "Fijian Dollar", countries: &["Fiji"] },
    Currency { code: "FKP", name: "Falkland Islands Pound", countries: &["Falkland Islands"] },
    Currency { code: "FRF", name: "French Franc", countries: &["Andorra", "France", "French Guiana", "French Southern and Antarctic Lands", "Guadeloupe", "Martinique", "Mayotte", "Monaco", "Réunion", "St. Barthélemy", "St. Martin", "St. Pierre & Miquelon"] },
    Currency { code: "GBP", name: "British Pound", countries: &["United Kingdom", "Guernsey", "Isle of Man", "Jersey", "South Georgia & South Sandwich Islands", "Tristan da Cunha"] },
    Currency { code: "GEK", name: "Georgian Kupon Larit", countries: &["Georgia"] },
    Currency { code: "GEL", name: "Georgian Lari", countries: &["Georgia"] },
    Currency { code: "GHC", name: "Ghanaian Cedi (1979–2007)", countries: &["Ghana"] },
    Currency { code: "GHS", name: "Ghanaian Cedi", countries: &["Ghana"] },
    Currency { code: "GIP", name: "Gibraltar Pound", countries: &["Gibraltar"] },
    Currency { code: "GMD", name: "Gambian Dalasi", countries: &["Gambia"] },
    Currency { code: "GNF", name: "Guinean Franc", countries: &["Guinea"] },
    Currency { code: "GNS", name: "Guinean Syli", countries: &["Guinea"] },
    Currency { code: "GQE", name: "Equatorial Guinean Ekwele", countries: &["Equatorial Guinea"] },
    Currency { code: "GRD", name: "Greek Drachma", countries: &["Greece"] },
    Currency { code: "GTQ", name: "Guatemalan Quetzal", countries: &["Guatemala"] },
    Currency { code: "GWE", name: "Portuguese Guinea Escudo", countries: &["Guinea-Bissau"] },
    Currency { code: "GWP", name: "Guinea-Bissau Peso", countries: &["Guinea-Bissau"] },
    Currency { code: "GYD", name: "Guyanaese Dollar", countries: &["Guyana"] },
    Currency { code: "HKD", name: "Hong Kong Dollar", countries: &["Hong Kong SAR China"] },
    Currency { code: "HNL", name: "Honduran Lempira", countries: &["Honduras"] },
    Currency { code: "HRD", name: "Croatian Dinar", countries: &["Croatia"] },
    Currency { code: "HRK", name: "Croatian Kuna", countries: &["Croatia"] },
    Currency { code: "HTG", name: "Haitian Gourde", countries: &["Haiti"] },
    Currency { code: "HUF", name: "Hungarian Forint", countries: &["Hungary"] },
    Currency { code: "IDR", name: "Indonesian Rupiah", countries: &["Indonesia"] },
    Currency { code: "IEP", name: "Irish Pound", countries: &["Ireland"] },
    Currency { code: "ILP", name: "Israeli Pound", countries: &["Israel", "Palestinian Territories"] },
    Currency { code: "ILR", name: "Israeli Shekel (1980–1985)", countries: &["Israel"] },
    Currency { code: "ILS", name: "Israeli New Shekel", countries: &["Israel", "Palestinian Territories"] },
    Currency { code: "INR", name: "Indian Rupee", countries: &["India", "Bhutan"] },
    Currency { code: "IQD", name: "Iraqi Dinar", countries: &["Iraq"] },
    Currency { code: "IRR", name: "Iranian Rial", countries: &["Iran"] },
    Currency { code: "ISJ", name: "Icelandic Króna (1918–1981)", countries: &["Iceland"] },
    Currency { code: "ISK", name: "Icelandic Króna", countries: &["Iceland"] },
    Currency { code: "ITL", name: "Italian Lira", countries: &["Italy", "San Marino", "Vatican City"] },
    Currency { code: "JMD", name: "Jamaican Dollar", countries: &["Jamaica"] },
    Currency { code: "JOD", name: "Jordanian Dinar", countries: &["Jordan", "Palestinian Territories"] },
    Currency { code: "JPY", name: "Japanese Yen", countries: &["Japan"] },
    Currency { code: "KES", name: "Kenyan Shilling", countries: &["Kenya"] },
    Currency { code: "KGS", name: "Kyrgyz Som", countries: &["Kyrgyzstan"] },
    Currency { code: "KHR", name: "Cambodian Riel", countries: &["Cambodia"] },
    Currency { code: "KMF", name: "Comorian Franc", countries: &["Comoros"] },
    Currency { code: "KPW", name: "North Korean Won", countries: &["North Korea"] },
    Currency { code: "KRH", name: "South Korean Hwan (1953–1962)", countries: &["South Korea"] },
    Currency { code: "KRO", name: "South Korean Won (1945–1953)", countries: &["South Korea"] },
    Currency { code: "KRW", name: "South Korean Won", countries: &["South Korea"] },
    Currency { code: "KWD", name: "Kuwaiti Dinar", countries: &["Kuwait"] },
    Currency { code: "KYD", name: "Cayman Islands Dollar", countries: &["Cayman Islands"] },
    Currency { code: "KZT", name: "Kazakhstani Tenge", countries: &["Kazakhstan"] },
    Currency { code: "LAK", name: "Laotian Kip", countries: &["Laos"] },
    Currency { code: "LBP", name: "Lebanese Pound", countries: &["Lebanon"] },
    Currency { code: "LKR", name: "Sri Lankan Rupee", countries: &["Sri Lanka"] },
    Currency { code: "LRD", name: "Liberian Dollar", countries: &["Liberia"] },
    Currency { code: "LSL", name: "Lesotho Loti", countries: &["Lesotho"] },
    Currency { code: "LTL", name: "Lithuanian Litas", countries: &["Lithuania"] },
    Currency { code: "LTT", name: "Lithuanian Talonas", countries: &["Lithuania"] },
    Currency { code: "LUC", name: "Luxembourgian Convertible Franc", countries: &[] },
    Currency { code: "LUF", name: "Luxembourgian Franc", countries: &["Luxembourg"] },
    Currency { code: "LUL", name: "Luxembourg Financial Franc", countries: &[] },
    Currency { code: "LVL", name: "Latvian Lats", countries: &["Latvia"] },
    Currency { code: "LVR", name: "Latvian Ruble", countries: &["Latvia"] },
    Currency { code: "LYD", name: "Libyan Dinar", countries: &["Libya"] },
    Currency { code: "MAD", name: "Moroccan Dirham", countries: &["Morocco", "Western Sahara"] },
    Currency { code: "MAF", name: "Moroccan Franc", countries: &["Morocco"] },
    Currency { code: "MCF", name: "Monegasque Franc", countries: &["Monaco"] },
    Currency { code: "MDC", name: "Moldovan Cupon", countries: &["Moldova"] },
    Currency { code: "MDL", name: "Moldovan Leu", countries: &["Moldova"] },
    Currency { code: "MGA", name: "Malagasy Ariary", countries: &["Madagascar"] },
    Currency { code: "MGF", name: "Malagasy Franc", countries: &["Madagascar"] },
    Currency { code: "MKD", name: "Macedonian Denar", countries: &["North Macedonia"] },
    Currency { code: "MKN", name: "Macedonian Denar (1992–1993)", countries: &["North Macedonia"] },
    Currency { code: "MLF", name: "Malian Franc", countries: &["Mali"] },
    Currency { code: "MMK", name: "Myanmar Kyat", countries: &["Myanmar (Burma)"] },
    Currency { code: "MNT", name: "Mongolian Tugrik", countries: &["Mongolia"] },
    Currency { code: "MOP", name: "Macanese Pataca", countries: &["Macao SAR China"] },
    Currency { code: "MRO", name: "Mauritanian Ouguiya (1973–2017)", countries: &["Mauritania"] },
    Currency { code: "MRU", name: "Mauritanian Ouguiya", countries: &["Mauritania"] },
    Currency { code: "MTL", name: "Maltese Lira", countries: &["Malta"] },
    Currency { code: "MTP", name: "Maltese Pound", countries: &["Malta"] },
    Currency { code: "MUR", name: "Mauritian Rupee", countries: &["Mauritius"] },
    Currency { code: "MVP", name: "Maldivian Rupee (1947–1981)", countries: &["Maldives"] },
    Currency { code: "MVR", name: "Maldivian Rufiyaa", countries: &["Maldives"] },
    Currency { code: "MWK", name: "Malawian Kwacha", countries: &["Malawi"] },
    Currency { code: "MXN", name: "Mexican Peso", countries: &["Mexico"] },
    Currency { code: "MXP", name: "Mexican Silver Peso (1861–1992)", countries: &["Mexico"] },
    Currency { code: "MXV", name: "Mexican Investment Unit", countries: &[] },
    Currency { code: "MYR", name: "Malaysian Ringgit", countries: &["Malaysia"] },
    Currency { code: "MZE", name: "Mozambican Escudo", countries: &["Mozambique"] },
    Currency { code: "MZM", name: "Mozambican Metical (1980–2006)", countries: &["Mozambique"] },
    Currency { code: "MZN", name: "Mozambican Metical", countries: &["Mozambique"] },
    Currency { code: "NAD", name: "Namibian Dollar", countries: &["Namibia"] },
    Currency { code: "NGN", name: "Nigerian Naira", countries: &["Nigeria"] },
    Currency { code: "NIC", name: "Nicaraguan Córdoba (1988–1991)", countries: &["Nicaragua"] },
    Currency { code: "NIO", name: "Nicaraguan Córdoba", countries: &["Nicaragua"] },
    Currency { code: "NLG", name: "Dutch Guilder", countries: &["Belgium", "Netherlands", "Suriname"] },
    Currency { code: "NOK", name: "Norwegian Krone", countries: &["Norway", "Bouvet Island", "Svalbard & Jan Mayen"] },
    Currency { code: "NPR", name: "Nepalese Rupee", countries: &["Nepal"] },
    Currency { code: "NZD", name: "New Zealand Dollar", countries: &["New Zealand", "Cook Islands", "Niue", "Pitcairn Islands", "Tokelau"] },
    Currency { code: "OMR", name: "Omani Rial", countries: &["Oman"] },
    Currency { code: "PAB", name: "Panamanian Balboa", countries: &["Panama"] },
    Currency { code: "PEI", name: "Peruvian Inti", countries: &["Peru"] },
    Currency { code: "PEN", name: "Peruvian Sol", countries: &["Peru"] },
    Currency { code: "PES", name: "Peruvian Sol (1863–1965)", countries: &["Peru"] },
    Currency { code: "PGK", name: "Papua New Guinean Kina", countries: &["Papua New Guinea"] },
    Currency { code: "PHP", name: "Philippine Peso", countries: &["Philippines"] },
    Currency { code: "PKR", name: "Pakistani Rupee", countries: &["Pakistan"] },
    Currency { code: "PLN", name: "Polish Zloty", countries: &["Poland"] },
    Currency { code: "PLZ", name: "Polish Zloty (1950–1995)", countries: &["Poland"] },
    Currency { code: "PTE", name: "Portuguese Escudo", countries: &["Cape Verde", "Portugal"] },
    Currency { code: "PYG", name: "Paraguayan Guarani", countries: &["Paraguay"] },
    Currency { code: "QAR", name: "Qatari Riyal", countries: &["Qatar"] },
    Currency { code: "RHD", name: "Rhodesian Dollar", countries: &["Zimbabwe"] },
    Currency { code: "ROL", name: "Romanian Leu (1952–2006)", countries: &["Romania"] },
    Currency { code: "RON", name: "Romanian Leu", countries: &["Romania"] },
    Currency { code: "RSD", name: "Serbian Dinar", countries: &["Serbia"] },
    Currency { code: "RUB", name: "Russian Ruble", countries: &["Russia"] },
    Currency { code: "RUR", name: "Russian Ruble (1991–1998)", countries: &["Armenia", "Azerbaijan", "Belarus", "Georgia", "Kyrgyzstan", "Russia", "Tajikistan", "Turkmenistan", "Ukraine"] },
    Currency { code: "RWF", name: "Rwandan Franc", countries: &["Rwanda"] },
    Currency { code: "SAR", name: "Saudi Riyal", countries: &["Saudi Arabia"] },
    Currency { code: "SBD", name: "Solomon Islands Dollar", countries: &["Solomon Islands"] },
    Currency { code: "SCR", name: "Seychellois Rupee", countries: &["Seychelles"] },
    Currency { code: "SDD", name: "Sudanese Dinar (1992–2007)", countries: &["Sudan"] },
    Currency { code: "SDG", name: "Sudanese Pound", countries: &["Sudan"] },
    Currency { code: "SDP", name: "Sudanese Pound (1957–1998)", countries: &["Sudan"] },
    Currency { code: "SEK", name: "Swedish Krona", countries: &["Sweden"] },
    Currency { code: "SGD", name: "Singapore Dollar", countries: &["Singapore"] },
    Currency { code: "SHP", name: "St. Helena Pound", countries: &["St. Helena, Ascension & Tristan da Cunha", "Ascension Island"] },
    Currency { code: "SIT", name: "Slovenian Tolar", countries: &["Slovenia"] },
    Currency { code: "SKK", name: "Slovak Koruna", countries: &["Slovakia"] },
    Currency { code: "SLE", name: "Sierra Leonean Leone", countries: &["Sierra Leone"] },
    Currency { code: "SLL", name: "Sierra Leonean Leone (1964—2022)", countries: &["Sierra Leone"] },
    Currency { code: "SOS", name: "Somali Shilling", countries: &["Somalia"] },
    Currency { code: "SRD", name: "Surinamese Dollar", countries: &["Suriname"] },
    Currency { code: "SRG", name: "Surinamese Guilder", countries: &["Suriname"] },
    Currency { code: "SSP", name: "South Sudanese Pound", countries: &["South Sudan"] },
    Currency { code: "STD", name: "São Tomé & Príncipe Dobra (1977–2017)", countries: &["São Tomé & Príncipe"] },
    Currency { code: "STN", name: "São Tomé & Príncipe Dobra", countries: &["São Tomé & Príncipe"] },
    Currency { code: "SUR", name: "Soviet Rouble", countries: &["Armenia", "Azerbaijan", "Belarus", "Estonia", "Georgia", "Kyrgyzstan", "Latvia", "Lithuania", "Turkmenistan", "Ukraine"] },
    Currency { code: "SVC", name: "Salvadoran Colón", countries: &["El Salvador"] },
    Currency { code: "SYP", name: "Syrian Pound", countries: &["Syria"] },
    Currency { code: "SZL", name: "Swazi Lilangeni", countries: &["Eswatini"] },
    Currency { code: "THB", name: "Thai Baht", countries: &["Thailand"] },
    Currency { code: "TJR", name: "Tajikistani Ruble", countries: &["Tajikistan"] },
    Currency { code: "TJS", name: "Tajikistani Somoni", countries: &["Tajikistan"] },
    Currency { code: "TMM", name: "Turkmenistani Manat (1993–2009)", countries: &["Turkmenistan"] },
    Currency { code: "TMT", name: "Turkmenistani Manat", countries: &["Turkmenistan"] },
    Currency { code: "TND", name: "Tunisian Dinar", countries: &["Tunisia"] },
    Currency { code: "TOP", name: "Tongan Paʻanga", countries: &["Tonga"] },
    Currency { code: "TPE", name: "Timorese Escudo", countries: &["Timor-Leste"] },
    Currency { code: "TRL", name: "Turkish Lira (1922–2005)", countries: &["Türkiye"] },
    Currency { code: "TRY", name: "Turkish Lira", countries: &["Türkiye"] },
    Currency { code: "TTD", name: "Trinidad & Tobago Dollar", countries: &["Trinidad & Tobago"] },
    Currency { code: "TWD", name: "New Taiwan Dollar", countries: &["Taiwan"] },
    Currency { code: "TZS", name: "Tanzanian Shilling", countries: &["Tanzania"] },
    Currency { code: "UAH", name: "Ukrainian Hryvnia", countries: &["Ukraine"] },
    Currency { code: "UAK", name: "Ukrainian Karbovanets", countries: &["Ukraine"] },
    Currency { code: "UGS", name: "Ugandan Shilling (1966–1987)", countries: &["Uganda"] },
    Currency { code: "UGX", name: "Ugandan Shilling", countries: &["Uganda"] },
    Currency { code: "USD", name: "US Dollar", countries: &["United States", "American Samoa", "British Indian Ocean Territory", "British Virgin Islands", "Caribbean Netherlands", "Diego Garcia", "Ecuador", "El Salvador", "Guam", "Haiti", "Marshall Islands", "Micronesia", "Northern Mariana Islands", "Palau", "Panama", "Puerto Rico", "Timor-Leste", "Turks & Caicos Islands", "U.S. Outlying Islands", "U.S. Virgin Islands", "Zimbabwe"] },
    Currency { code: "USN", name: "US Dollar (Next day)", countries: &[] },
    Currency { code: "USS", name: "US Dollar (Same day)", countries: &[] },
    Currency { code: "UYI", name: "Uruguayan Peso (Indexed Units)", countries: &[] },
    Currency { code: "UYP", name: "Uruguayan Peso (1975–1993)", countries: &["Uruguay"] },
    Currency { code: "UYU", name: "Uruguayan Peso", countries: &["Uruguay"] },
    Currency { code: "UYW", name: "Uruguayan Nominal Wage Index Unit", countries: &[] },
    Currency { code: "UZS", name: "Uzbekistani Som", countries: &["Uzbekistan"] },
    Currency { code: "VEB", name: "Venezuelan Bolívar (1871–2008)", countries: &["Venezuela"] },
    Currency { code: "VED", name: "Bolívar Soberano", countries: &[] },
    Currency { code: "VEF", name: "Venezuelan Bolívar (2008–2018)", countries: &["Venezuela"] },
    Currency { code: "VES", name: "Venezuelan Bolívar", countries: &["Venezuela"] },
    Currency { code: "VND", name: "Vietnamese Dong", countries: &["Vietnam"] },
    Currency { code: "VNN", name: "Vietnamese Dong (1978–1985)", countries: &["Vietnam"] },
    Currency { code: "VUV", name: "Vanuatu Vatu", countries: &["Vanuatu"] },
    Currency { code: "WST", name: "Samoan Tala", countries: &["Samoa"] },
    Currency { code: "XAF", name: "Central African CFA Franc", countries: &["Cameroon", "Central African Republic", "Chad", "Congo - Brazzaville", "Equatorial Guinea", "Gabon"] },
    Currency { code: "XAG", name: "Silver", countries: &[] },
    Currency { code: "XAU", name: "Gold", countries: &[] },
    Currency { code: "XBA", name: "European Composite Unit", countries: &[] },
    Currency { code: "XBB", name: "European Monetary Unit", countries: &[] },
    Currency { code: "XBC", name: "European Unit of Account (XBC)", countries: &[] },
    Currency { code: "XBD", name: "European Unit of Account (XBD)", countries: &[] },
    Currency { code: "XCD", name: "East Caribbean Dollar", countries: &["Anguilla", "Antigua & Barbuda", "Dominica", "Grenada", "Montserrat", "St. Kitts & Nevis", "St. Lucia", "St. Vincent & Grenadines"] },
    Currency { code: "XCG", name: "Caribbean guilder", countries: &["Curaçao", "Sint Maarten"] },
    Currency { code: "XDR", name: "Special Drawing Rights", countries: &[] },
    Currency { code: "XEU", name: "European Currency Unit", countries: &[] },
    Currency { code: "XFO", name: "French Gold Franc", countries: &[] },
    Currency { code: "XFU", name: "French UIC-Franc", countries: &[] },
    Currency { code: "XOF", name: "West African CFA Franc", countries: &["Benin", "Burkina Faso", "Côte d’Ivoire", "Guinea-Bissau", "Mali", "Niger", "Senegal", "Togo"] },
    Currency { code: "XPD", name: "Palladium", countries: &[] },
    Currency { code: "XPF", name: "CFP Franc", countries: &["French Polynesia", "New Caledonia", "Wallis & Futuna"] },
    Currency { code: "XPT", name: "Platinum", countries: &[] },
    Currency { code: "XRE", name: "RINET Funds", countries: &[] },
    Currency { code: "XSU", name: "Sucre", countries: &[] },
    Currency { code: "XTS", name: "Testing Currency Code", countries: &[] },
    Currency { code: "XUA", name: "ADB Unit of Account", countries: &[] },
    Currency { code: "XXX", name: "Unknown Currency", countries: &[] },
    Currency { code: "YDD", name: "Yemeni Dinar", countries: &[] },
    Currency { code: "YER", name: "Yemeni Rial", countries: &["Yemen"] },
    Currency { code: "YUD", name: "Yugoslavian Hard Dinar (1966–1990)", countries: &["Bosnia & Herzegovina", "Croatia"] },
    Currency { code: "YUM", name: "Yugoslavian New Dinar (1994–2002)", countries: &["Kosovo", "Montenegro", "Serbia"] },
    Currency { code: "YUN", name: "Yugoslavian Convertible Dinar (1990–1992)", countries: &["Bosnia & Herzegovina", "Croatia"] },
    Currency { code: "YUR", name: "Yugoslavian Reformed Dinar (1992–1993)", countries: &["Bosnia & Herzegovina"] },
    Currency { code: "ZAL", name: "South African Rand (financial)", countries: &[] },
    Currency { code: "ZAR", name: "South African Rand", countries: &["South Africa", "Lesotho", "Namibia"] },
    Currency { code: "ZMK", name: "Zambian Kwacha (1968–2012)", countries: &["Zambia"] },
    Currency { code: "ZMW", name: "Zambian Kwacha", countries: &["Zambia"] },
    Currency { code: "ZRN", name: "Zairean New Zaire (1993–1998)", countries: &["Congo - Kinshasa"] },
    Currency { code: "ZRZ", name: "Zairean Zaire (1971–1993)", countries: &["Congo - Kinshasa"] },
    Currency { code: "ZWD", name: "Zimbabwean Dollar (1980–2008)", countries: &["Zimbabwe"] },
    Currency { code: "ZWG", name: "Zimbabwean Gold", countries: &["Zimbabwe"] },
    Currency { code: "ZWL", name: "Zimbabwean Dollar (2009–2024)", countries: &["Zimbabwe"] },
    Currency { code: "ZWR", name: "Zimbabwean Dollar (2008)", countries: &["Zimbabwe"] },
];

/// The currency that matches `code`, or None when the code is unknown. Case and
/// surrounding spaces do not matter.
fn find(code: &str) -> Option<&'static Currency> {
    let trimmed = code.trim();
    if trimmed.is_empty() || trimmed.len() > 8 || !trimmed.is_ascii() {
        return None;
    }
    let mut key = [0u8; 8];
    for (slot, byte) in key.iter_mut().zip(trimmed.as_bytes()) {
        *slot = byte.to_ascii_uppercase();
    }
    let key = std::str::from_utf8(&key[..trimmed.len()]).ok()?;
    TABLE
        .binary_search_by(|entry| entry.code.cmp(key))
        .ok()
        .map(|index| &TABLE[index])
}

/// The English name of `code`, or "" when CLDR has none.
pub fn name(code: &str) -> &'static str {
    find(code).map(|entry| entry.name).unwrap_or("")
}

/// The places that use `code`, the main issuer first, or nothing when the
/// currency belongs to no one place (a fund, a metal, a test code).
pub fn countries(code: &str) -> &'static [&'static str] {
    find(code).map(|entry| entry.countries).unwrap_or(&[])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn table_matches_the_cldr_fixture() {
        let json: serde_json::Value = serde_json::from_str(include_str!(
            "../tests/fixtures/cldr-currency-names-en.json"
        ))
        .expect("the vendored CLDR extract parses");
        let currencies = json["currencies"].as_object().expect("currencies");
        assert_eq!(TABLE.len(), currencies.len(), "the table and the fixture disagree");
        for (code, entry) in currencies {
            let found = find(code).unwrap_or_else(|| {
                panic!("{code} is not in the table - run `cargo run --example gen_currency_names`")
            });
            assert_eq!(
                found.name,
                entry["name"].as_str().unwrap_or(""),
                "{code} name is out of step with the fixture - run `cargo run --example gen_currency_names`"
            );
            let want: Vec<&str> = entry["countries"]
                .as_array()
                .map(|list| list.iter().filter_map(|value| value.as_str()).collect())
                .unwrap_or_default();
            assert_eq!(
                found.countries, want.as_slice(),
                "{code} countries are out of step with the fixture - run `cargo run --example gen_currency_names`"
            );
        }
    }

    #[test]
    fn table_is_sorted_and_well_formed() {
        assert!(TABLE.windows(2).all(|pair| pair[0].code < pair[1].code));
        for entry in TABLE {
            assert_eq!(entry.code.len(), 3, "{} is not an ISO code", entry.code);
            assert!(
                entry.code.bytes().all(|byte| byte.is_ascii_uppercase()),
                "{} is not upper case",
                entry.code
            );
            assert!(!entry.name.is_empty(), "{} has no name", entry.code);
            assert!(
                entry.countries.iter().all(|country| !country.is_empty()),
                "{} has an empty country",
                entry.code
            );
        }
    }

    #[test]
    fn lookup_ignores_case_and_space() {
        assert_eq!(name(" php "), "Philippine Peso");
        assert_eq!(countries("usd").first(), Some(&"United States"));
        assert_eq!(countries("EUR").first(), Some(&"European Union"));
        assert_eq!(name(""), "");
        assert_eq!(name("ZZZ"), "");
        assert!(countries("ZZZ").is_empty());
        assert!(countries("XDR").is_empty());
    }
}
