// Browser preview only (npm run dev): a demo library so the screens can be designed and
// checked without a phone. "The Salt Road" is original sample text written for this preview.
import { seedDemo, type MemBook } from "./data";

const SALT = [
  {
    title: "The Caravan",
    paras: [
      "The caravan left before the sun had cleared the dunes. Amara walked at the back, where the salt dust was thickest, counting camels the way her grandmother had taught her: by the bells, not the bodies. Eleven bells. Eleven was a good number for the road.",
      "By noon the wind turned and brought the smell of the sea, though the sea was still nine days away. Old Tesfaye laughed when she said so. <em>That is not the sea,</em> he said. <em>That is the memory of it. The salt remembers where it came from.</em>",
      "She did not believe him, not then. But that night, when the fires were low and the camels had folded themselves into the sand, she pressed a slab of salt to her ear the way children press shells, and she was almost sure she heard waves.",
      "In the morning the slab was wet with dew, and the dew tasted of nothing at all. Tesfaye said that was the sea forgetting, which was the saddest thing he knew, and then he would not talk about it any more.",
      "They walked through the heat of the day with cloths over their faces. The guide, a woman named Mariam who had made the crossing forty times, sang under her breath, a song with no words that rose when the dunes rose and fell when they fell.",
      "Amara learned the song by the third day. By the fifth she knew where it would go next, and by the seventh she found she could tell, from the song alone, whether the ground ahead would be soft or hard.",
    ],
  },
  {
    title: "The Well at Taoudenni",
    paras: [
      "The well at Taoudenni was older than any of the stories about it. The stone lip had been worn smooth by rope, and the rope had been worn smooth by hands, and the hands, Mariam said, had been worn smooth by waiting.",
      "They drew water until the camels would drink no more. Then they drew water for the skins, and then for the cooking, and then, because Tesfaye insisted, a single cup for the well itself, poured back in so that it would remember them.",
      "Amara asked why a well would need to remember anyone. Tesfaye looked at her for a long time, the way he looked at the horizon when he was deciding whether the clouds there were clouds.",
      "<em>Everything that gives,</em> he said at last, <em>wants to know that it was received.</em>",
      "That night the stars came down so close that Amara could see the dust between them. She lay on her back and counted, not stars but the spaces, and fell asleep somewhere past three hundred.",
    ],
  },
  {
    title: "Nine Days",
    paras: [
      "On the ninth day the ground began to change. The sand grew coarse and pale, and then it was not sand at all but a crust that broke under the camels' feet with a sound like bread.",
      "Mariam stopped singing. Nobody asked her why. They could all see the white line on the horizon, too straight to be a dune, too bright to be sky.",
      "Amara ran ahead, which she had been told never to do, and stood at the edge where the crust gave way to water so still it held the whole sky upside down.",
      "She knelt and touched it. It was warm, and it tasted of salt, and somewhere very far away, she was almost sure, it remembered her.",
    ],
  },
];

function html(ch: { title: string; paras: string[] }, n: number): string {
  return `<h2>${n}. ${ch.title}</h2>\n` + ch.paras.map((p) => `<p>${p}</p>`).join("\n");
}

function filler(title: string, seed: number): string[] {
  const lines = [
    "The rain had been falling since morning, soft and steady, the kind of rain that makes a city quieter instead of louder.",
    "She kept the letters in a tin box under the bed, sorted not by date but by the colour of the ink.",
    "Nobody in the village could remember who had planted the first tree, only that it had always been there, and that it had always leaned towards the river.",
    "He had learned to repair engines the way other people learn languages: by listening first, and only later by speaking.",
    "At the night market the lanterns swung on their wires, and every stall sold something you had not known you were looking for.",
  ];
  return [`<h2>${title}</h2>`, ...Array.from({ length: 30 }, (_, i) => `<p>${lines[(i + seed) % lines.length]} ${lines[(i * 3 + seed) % lines.length]}</p>`)];
}

function memBook(
  id: string,
  title: string,
  author: string,
  colors: [string, string],
  chapters: string[],
  pos: { chapter: number; fraction: number },
  opened: number,
  finished = false,
): MemBook {
  const d = document.createElement("div");
  return {
    id,
    title,
    author,
    language: "en",
    format: "epub",
    chapters: chapters.map((h, i) => {
      d.innerHTML = h;
      return { title: d.querySelector("h2")?.textContent?.replace(/^\d+\.\s*/, "") ?? `Chapter ${i + 1}`, chars: (d.textContent ?? "").length * 18 };
    }),
    toc: [],
    cover: null,
    colors,
    position: pos,
    finished,
    bookmarks: [],
    html: chapters,
    addedMs: Date.now() - 30 * 86400000,
    openedMs: opened,
  };
}

export async function installFakes(): Promise<void> {
  const params = new URLSearchParams(location.search);
  if (params.has("shots")) document.documentElement.classList.add("shots");
  if (!params.has("demo")) return;
  const now = Date.now();
  const salt = memBook(
    "salt",
    "The Salt Road",
    "J. Okafor",
    ["#1F3A5F", "#F3EBDD"],
    SALT.map((c, i) => html(c, i + 1)),
    { chapter: 1, fraction: 0 },
    now - 3600000,
  );
  salt.toc = SALT.map((c, i) => ({ title: `${i + 1}. ${c.title}`, chapter: i, depth: 0 }));
  salt.chapters = salt.chapters.map((c, i) => ({ ...c, chars: [40000, 31000, 22000][i] }));
  salt.bookmarks = [
    { id: "bm1", chapter: 0, fraction: 0.1, snippet: "By noon the wind turned and brought the smell of the sea…", createdMs: now - 86400000 },
  ];
  const others: [string, string, [string, string], number, boolean][] = [
    ["Monsoon Letters", "Meera Rao", ["#E8D5B5", "#2A2218"], 0.32, false],
    ["Small Engines", "L. Brandt", ["#C8553D", "#FFF4EC"], 0, false],
    ["Rivers of Iron", "S. Kulkarni", ["#2E6E5E", "#F1F7F4"], 1, true],
    ["Night Bazaar", "A. Haddad", ["#3D3B4F", "#EDEBF7"], 0.71, false],
    ["Paper Moons", "T. Lin", ["#F2C14E", "#2A2007"], 0, false],
    ["The Quiet Hour", "E. Moreau", ["#D9DEE7", "#1E2633"], 1, true],
    ["Field Notes on Rain", "K. Mensah", ["#6B3E57", "#F8ECF2"], 0.12, false],
    ["The Lighthouse Keeper's Atlas", "R. Iyer", ["#4A6B2E", "#F2F7EC"], 0, false],
  ];
  const books = [
    salt,
    ...others.map(([t, a, c, p, f], i) =>
      memBook(`b${i}`, t, a, c, [filler(t, i).join("\n"), filler(t, i + 2).join("\n")], { chapter: p >= 1 ? 1 : 0, fraction: p >= 1 ? 1 : p * 2 }, p > 0 ? now - (i + 2) * 86400000 : 0, f),
    ),
  ];
  seedDemo(books);
  // Progress shown in the design: chapter 2 of 3 at about 64 %.
  salt.position = { chapter: 1, fraction: 0.4 };
}
