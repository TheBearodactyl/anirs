use anyhow::Result;

pub fn decode_provider_url(encoded: &str) -> Result<String> {
    let encoded = if encoded.starts_with("--") {
        encoded.strip_prefix("--").unwrap()
    } else {
        encoded
    };

    let hex_chars: Vec<char> = encoded.chars().collect();
    let mut result = String::new();

    let mut i = 0;
    while i < hex_chars.len() {
        if i + 1 < hex_chars.len() {
            let hex_pair: String = hex_chars[i..i + 2].iter().collect();

            let decoded_char = match hex_pair.as_str() {
                "79" => 'A',
                "7a" => 'B',
                "7b" => 'C',
                "7c" => 'D',
                "7d" => 'E',
                "7e" => 'F',
                "7f" => 'G',
                "70" => 'H',
                "71" => 'I',
                "72" => 'J',
                "73" => 'K',
                "74" => 'L',
                "75" => 'M',
                "76" => 'N',
                "77" => 'O',
                "68" => 'P',
                "69" => 'Q',
                "6a" => 'R',
                "6b" => 'S',
                "6c" => 'T',
                "6d" => 'U',
                "6e" => 'V',
                "6f" => 'W',
                "60" => 'X',
                "61" => 'Y',
                "62" => 'Z',
                "59" => 'a',
                "5a" => 'b',
                "5b" => 'c',
                "5c" => 'd',
                "5d" => 'e',
                "5e" => 'f',
                "5f" => 'g',
                "50" => 'h',
                "51" => 'i',
                "52" => 'j',
                "53" => 'k',
                "54" => 'l',
                "55" => 'm',
                "56" => 'n',
                "57" => 'o',
                "48" => 'p',
                "49" => 'q',
                "4a" => 'r',
                "4b" => 's',
                "4c" => 't',
                "4d" => 'u',
                "4e" => 'v',
                "4f" => 'w',
                "40" => 'x',
                "41" => 'y',
                "42" => 'z',
                "08" => '0',
                "09" => '1',
                "0a" => '2',
                "0b" => '3',
                "0c" => '4',
                "0d" => '5',
                "0e" => '6',
                "0f" => '7',
                "00" => '8',
                "01" => '9',
                "15" => '-',
                "16" => '.',
                "67" => '_',
                "46" => '~',
                "02" => ':',
                "17" => '/',
                "07" => '?',
                "1b" => '#',
                "63" => '[',
                "65" => ']',
                "78" => '@',
                "19" => '!',
                "1c" => '$',
                "1e" => '&',
                "10" => '(',
                "11" => ')',
                "12" => '*',
                "13" => '+',
                "14" => ',',
                "03" => ';',
                "05" => '=',
                "1d" => '%',
                _ => {
                    if let Ok(byte_val) = u8::from_str_radix(&hex_pair, 16) {
                        byte_val as char
                    } else {
                        result.push_str(&hex_pair);
                        i += 2;
                        continue;
                    }
                }
            };
            result.push(decoded_char);
            i += 2;
        } else {
            i += 1;
        }
    }

    if result.ends_with("/clock") {
        result.push_str(".json");
    }

    println!("{result}");
    Ok(result)
}
