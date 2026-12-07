const ROMAJI_TABLE: Record<string, string> = {
  // 3-char clusters & yoon
  kya: "きゃ", kyu: "きゅ", kyo: "きょ",
  sha: "しゃ", shu: "しゅ", sho: "しょ", sya: "しゃ", syu: "しゅ", syo: "しょ",
  cha: "ちゃ", chu: "ちゅ", cho: "ちょ", tya: "ちゃ", tyu: "ちゅ", tyo: "ちょ",
  nya: "にゃ", nyu: "にゅ", nyo: "にょ",
  hya: "ひゃ", hyu: "ひゅ", hyo: "ひょ",
  mya: "みゃ", myu: "みゅ", myo: "みょ",
  rya: "りゃ", ryu: "りゅ", ryo: "りょ",
  gya: "ぎゃ", gyu: "ぎゅ", gyo: "ぎょ",
  ja: "じゃ", ju: "じゅ", jo: "じょ", jya: "じゃ", jyu: "じゅ", jyo: "じょ", zya: "じゃ", zyu: "じゅ", zyo: "じょ",
  bya: "びゃ", byu: "びゅ", byo: "びょ",
  pya: "ぴゃ", pyu: "ぴゅ", pyo: "ぴょ",
  shi: "し", chi: "ち", tsu: "つ",
  xtu: "っ", xtsu: "っ", ltu: "っ",
  xya: "ゃ", xyu: "ゅ", xyo: "ょ",
  // 2-char syllables
  ka: "か", ki: "き", ku: "く", ke: "け", ko: "こ",
  sa: "さ", si: "し", su: "す", se: "せ", so: "そ",
  ta: "た", ti: "ち", tu: "つ", te: "て", to: "と",
  na: "な", ni: "に", nu: "ぬ", ne: "ね", no: "の",
  ha: "は", hi: "ひ", fu: "ふ", hu: "ふ", he: "へ", ho: "ほ",
  ma: "ま", mi: "み", mu: "む", me: "め", mo: "も",
  ya: "や", yu: "ゆ", yo: "よ",
  ra: "ら", ri: "り", ru: "る", re: "れ", ro: "ろ",
  wa: "わ", wo: "を", nn: "ん", "n'": "ん",
  ga: "が", gi: "ぎ", gu: "ぐ", ge: "げ", go: "ご",
  za: "ざ", ji: "じ", zi: "じ", zu: "ず", ze: "ぜ", zo: "ぞ",
  da: "だ", di: "ぢ", du: "づ", de: "で", do: "ど",
  ba: "ば", bi: "び", bu: "ぶ", be: "べ", bo: "ぼ",
  pa: "ぱ", pi: "ぴ", pu: "ぷ", pe: "ぺ", po: "ぽ",
  // Vowels & punctuation
  a: "あ", i: "い", u: "う", e: "え", o: "お",
  "-": "ー",
};

const VOWELS = new Set(["a", "i", "u", "e", "o", "y"]);

/**
 * WanaKana-inspired real-time Romaji -> Hiragana converter for live input fields.
 * Leaves trailing incomplete romaji consonants intact while typing (e.g. "tabem" -> "たべm" -> "たべます").
 */
export function convertLiveRomaji(input: string): string {
  let out = "";
  let i = 0;

  while (i < input.length) {
    const ch = input[i];
    // Preserve already-typed Japanese or whitespace
    if (!/[a-zA-Z'-]/.test(ch)) {
      out += ch;
      i += 1;
      continue;
    }

    const rest = input.slice(i).toLowerCase();

    // Handle 'n' followed by consonant (not vowel/y/n/') -> ん
    if (
      rest[0] === "n" &&
      rest.length >= 2 &&
      /[a-z]/.test(rest[1]) &&
      !VOWELS.has(rest[1]) &&
      rest[1] !== "n"
    ) {
      out += "ん";
      i += 1;
      continue;
    }

    // Handle double consonant sokuon (e.g. kka -> っか, tte -> って)
    if (
      rest.length >= 2 &&
      rest[0] === rest[1] &&
      /[bcdfghjklmpqrstvwxz]/.test(rest[0]) &&
      rest[0] !== "n"
    ) {
      out += "っ";
      i += 1;
      continue;
    }

    let matched = false;
    for (const len of [4, 3, 2, 1]) {
      if (rest.length >= len) {
        const chunk = rest.slice(0, len);
        if (ROMAJI_TABLE[chunk]) {
          out += ROMAJI_TABLE[chunk];
          i += len;
          matched = true;
          break;
        }
      }
    }

    if (!matched) {
      out += input[i];
      i += 1;
    }
  }

  return out;
}

export function finalizeRomaji(input: string): string {
  const converted = convertLiveRomaji(input);
  // Convert trailing standalone 'n' at end of word into 'ん' on submit
  return converted.replace(/n$/i, "ん");
}
