# Промты портретов для ChatGPT

Каждый промт отдельным сообщением в одном чате: так стиль у всех будет общий.
Нарисованы в ChatGPT 30.12.2026. Чтобы заменить, картинки сохранить в `art\src` с именами `<кто>-<облик>.png` (`magos`, `iris`, `skull`, `heretek`; облики 1-4), поправить кадр и светящиеся места в `faces.py`, запустить `python art/faces.py` и собрать игру.

## 1. Ирида → iris-1.png
```
Create a square 1024x1024 image: a character portrait for a visual novel.
Style: polished modern anime visual novel art, clean thin lineart, rich cel shading with large clear shapes, detailed expressive eyes, strong rim light, high contrast between the character and the background. Not chibi, not 3D, not photorealistic.
Framing: chest-up, one character in the center, head turned slightly three-quarter toward the viewer's left, eyes at about 40% from the top. The head takes about half of the image height, the whole head with a small margin above it is inside the frame, nothing important in the outer 10% at the left and right edges.
Character: a confident adult woman, about 27, gothic tech-priestess engineer, keeper of a ship reactor. Copper-orange hair to the shoulders with thin braids and a few red and brass cables woven in. Left eye warm amber. Her right eye was lost and replaced by an elegant cybernetic eye glowing cyan in a slim brass ring, the rest of the face is natural and beautiful. Brass goggles pushed up on her forehead, small brass headset with an antenna. Crimson hooded robe with white stepped geometric trim, the hood is down, high dark collar, brass cog brooch, red wax seal with a parchment strip. A warm, slightly teasing smile.
Background: dark teal reactor hall, out of focus, one giant dim cog, cyan light from behind.
No text, no letters, no watermark, no frame, no extra characters.
```

## 2. Кассиан → magos-1.png
```
Same art style, same square 1024x1024 format and the same framing as the previous portrait, but the head is turned slightly toward the viewer's right.
Character: a noble old man, about 65, gothic tech-priest archmage and ship captain. Handsome lined face, long silver hair, short neat silver beard, calm tired wise golden eyes, a brass monocle lens over one eye, a thin scar on the cheek. A deep crimson hood is up, with a wide gold trim of small cog teeth and a brass cog emblem above the forehead. Brass respirator lowered under the chin so the whole face is visible, ribbed hoses going down over the shoulders, brass chains, red wax seals with parchment strips. A stern but kind look.
Background: dark warm brown forge cathedral, out of focus, a large brass cog like a halo behind the head, soft golden light and sparks.
No text, no letters, no watermark, no frame, no extra characters.
```

## 3. КИР-0 → skull-1.png
```
Same art style and the same square 1024x1024 format. The object is centered, fills about 80% of the height, turned slightly toward the viewer's right.
Character: a charming floating servo-skull, a ship's accountant and chronicler with a dry sense of humor. Polished ivory skull with brass plating on one side, two large round teal-green glowing lens eyes of different size, one with a brass monocle ring, which make it look skeptical and a little smug. A lit candle with melted wax on top, a thin brass antenna, red wax seal with parchment strips, black and red cables hanging below. Two thin brass mechanical arms: one holds a white quill, the other an unrolled parchment ledger without readable text.
Background: dark green archive room, out of focus, dim cogs and shelves, green light from behind.
No text, no letters, no watermark, no frame, no extra characters.
```

## 4. Мальвекс → heretek-1.png
```
Same art style, same square 1024x1024 format and the same framing as the first portrait, head turned slightly toward the viewer's left, chin a little down, looking from under the brows.
Character: a dangerous handsome man, about 35, a fallen tech-priest, the main villain. Pale skin, long black hair with dark crimson tips, two curved bone horns fixed to the head with steel clamps. One half of the face is a cracked steel mask with a burning red eye in it, the other half is human with a sharp red eye. A cold confident smirk with a small fang. Black spiked armor over a torn dark robe, tubes with glowing toxic green liquid at the collar, a red eight-pointed star on the chest. Horns are fully inside the frame.
Background: dark crimson ruined forge, out of focus, a broken black cog behind him, red light from behind and faint green light from below.
No text, no letters, no watermark, no frame, no extra characters.
```

# Другие облики

Каждому свой чат, три промта подряд: от второго и третьего требуется не повторять предыдущих.

## Ирида → iris-2.png
```
Create a square 1024x1024 image: a character portrait for a visual novel. Style: polished modern anime visual novel art, clean thin lineart, rich cel shading with large clear shapes, detailed expressive eyes, strong rim light, high contrast with the background. Not chibi, not 3D, not photorealistic. Framing: chest-up, one character in the center, large head about half of the image height, fully inside the frame with a small margin above. Setting: gothic tech-priests who worship machines: brass cogs, robes with cog-tooth trim, cables, wax seals. No text, no letters, no watermark, no frame. Character: a cold, flawless, elegant adult woman, about 30, chief reactor engineer. Very long straight platinum blonde hair, porcelain skin, sharp ice-blue eye, the other eye is a violet glowing cybernetic lens in a thin silver ring. Strict emotionless gaze from slightly above, closed lips, raised chin. White and midnight-blue robe with silver cog-tooth trim, high stiff collar, silver cog tiara, thin silver earrings like circuits. Background: frozen dark blue reactor hall with pale light, out of focus.
```

## Ирида → iris-3.png
```
Create a new image, a completely different character in the same art style, format and framing, sharing no colors, face or hairstyle with the previous one. Character: a tough daring adult woman mechanic, about 28, dark brown skin, athletic build, very short curly hair with shaved sides dyed bright turquoise at the tips, a wide cocky grin, a smear of engine oil and freckles of welding burns on the cheek, warm hazel eye, the other eye is a round industrial brass camera lens with an orange glow. Heavy mustard-yellow work jacket with rolled-up sleeves and leather straps over a grey sleeveless top with a high neck, brass mechanical forearm, a huge wrench resting on her shoulder, small brass ear piercings like nuts. Background: sunny orange-yellow hangar with sparks from welding, out of focus. No text, no letters, no watermark, no frame.
```

## Ирида → iris-4.png
```
Create a new image, a completely different character in the same art style, format and framing, sharing no colors, face or hairstyle with the two previous ones. Character: a sleepy melancholic genius, an adult woman about 26, long messy black hair with straight blunt bangs and a few loose strands, pale skin, light dark circles, half-closed violet eye, the other eye covered by a black metal eyepatch with a small glowing magenta rune-like cog, a tiny dreamy half-smile, head resting on her hand. Oversized dark plum hooded robe slipping into soft folds with thin copper cog-tooth trim, big round copper headphones with magenta lights around the neck, a steaming cup of tea in a mechanical spider-like helper arm. Background: dark purple night workshop with hanging tiny lamps like stars, out of focus. No text, no letters, no watermark, no frame.
```

## Кассиан → magos-2.png
```
Create a square 1024x1024 image: a character portrait for a visual novel. Style: polished modern anime visual novel art, clean thin lineart, rich cel shading with large clear shapes, detailed expressive eyes, strong rim light, high contrast with the background. Not chibi, not 3D, not photorealistic. Framing: chest-up, one character in the center, large head about half of the image height, fully inside the frame with a small margin above. Setting: gothic tech-priests who worship machines: brass cogs, robes with cog-tooth trim, cables, wax seals. No text, no letters, no watermark, no frame. Character: a huge jolly old ship captain, about 60, broad shoulders, tanned weathered skin, completely bald head with a brass plate and engraved cogs on the scalp, a very thick black-and-grey braided beard with brass rings, bushy eyebrows, warm brown eyes with laugh wrinkles, one gold tooth in a broad hearty grin. Heavy riveted bronze armor over an orange-brown leather engineer coat with fur collar, big mechanical shoulder, pipe-like exhaust on the back. Background: hot orange foundry with molten metal, out of focus.
```

## Кассиан → magos-3.png
```
Create a new image, a completely different character in the same art style, format and framing, sharing no colors, face or shapes with the previous one. Character: a strict aristocratic fleet captain and tech-priest, a slim handsome man about 40, short perfectly combed black hair with silver temples, clean-shaven except a thin elegant moustache, thin rectangular glasses with faint green data light, cold grey-green eyes, a skeptical raised eyebrow, tight lips. Dark emerald and black naval greatcoat with silver cog-tooth trim, epaulettes with cogs, a white cravat with a cog pin, black glove adjusting the glasses, a fine cable from the temple into the collar. Background: dark green captain's bridge with round brass navigation instruments, out of focus. No hood, no beard. No text, no letters, no watermark, no frame.
```

## Кассиан → magos-4.png
```
Create a new image, a completely different character in the same art style, format and framing, sharing no colors, face or shapes with the two previous ones. Character: a mysterious ancient archmage captain who is almost entirely a machine: no human face visible, instead a graceful ivory-white and rose-gold ceremonial mask with a calm engraved face, one large round blue glowing lens in the forehead and two narrow glowing blue eye slits, thin silver tubes instead of a beard flowing down like a waterfall. A tall layered cobalt-blue hood and mantle with star-map embroidery and white cog-tooth trim, a rotating armillary sphere of thin gold rings around the head like a halo, a long slender mechanical hand raised in a calm blessing gesture. Background: deep blue observatory with stars and a giant telescope, out of focus. No text, no letters, no watermark, no frame.
```

## КИР-0 → skull-2.png
```
Create a square 1024x1024 image: a character portrait for a visual novel. Style: polished modern anime visual novel art, clean thin lineart, rich cel shading with large clear shapes, detailed expressive eyes, strong rim light, high contrast with the background. Not 3D, not photorealistic. Framing: one character in the center, fills about 80% of the image, fully inside the frame. Setting: gothic tech-priests who worship machines: brass cogs, cables, wax seals. No text, no letters, no watermark, no frame. Character: an adorable cheerful floating servo-skull mascot, the ship's accountant. Small round smooth white ceramic skull, almost spherical, with two huge sparkling sky-blue anime eyes on glossy screens, tiny teeth in a happy smile, light pink blush lamps on the cheeks, a tiny red hood like a cape with white cog-tooth trim, a small brass propeller on top, two little mitten-like brass hands hugging an oversized golden abacus. Background: cozy bright workshop with warm lamps and light blue sky window, out of focus.
```

## КИР-0 → skull-3.png
```
Create a new image, a completely different character in the same art style and square format, sharing no colors or shapes with the previous one. Character: a lazy arrogant floating servo-cat, the ship's accountant: a sleek black metal cat skull with gold engraved lines and tall pointed ears with gold rings, half-closed glowing amber eyes with slit pupils, a bored superior look, thin wire whiskers, a long segmented mechanical tail curling around it, gold chains and one red wax seal like a collar medal, a small black quill held by the tip of the tail. Background: dark violet night library with candles and gold cogs, out of focus. One character in the center, fills about 80% of the image, fully inside the frame. No text, no letters, no watermark, no frame.
```

## КИР-0 → skull-4.png
```
Create a new image, a completely different character in the same art style and square format, sharing no colors or shapes with the two previous ones. Character: a gloomy sarcastic floating servo-raven, the ship's old archivist: a large weathered bone-grey raven skull with a long curved copper beak covered in green patina, one round eye socket holding a cold white glowing lens with a small copper pince-nez, the other eye a thin glowing slit, a thick collar of dark blue-grey metal feathers shaped like blades, a crooked top hat made of a rusty copper chimney with a thin smoke, two copper bird claws holding a stack of old paper folders tied with string. Background: foggy grey-blue rainy tower archive with a tall window, out of focus. One character in the center, fills about 80% of the image, fully inside the frame. No text, no letters, no watermark, no frame.
```

## Мальвекс → heretek-2.png
```
Create a square 1024x1024 image: a character portrait for a visual novel. Style: polished modern anime visual novel art, clean thin lineart, rich cel shading with large clear shapes, detailed expressive eyes, strong rim light, high contrast with the background. Not chibi, not 3D, not photorealistic. Framing: chest-up, one character in the center, large head about half of the image height, fully inside the frame with a small margin above. Setting: gothic tech-priests who worship machines: brass cogs, robes with cog-tooth trim, cables, wax seals. No text, no letters, no watermark, no frame. Character: the villain, a false saint: an elegant adult man, about 30, angelic and unsettling, soft gentle smile, half-closed pale golden eyes with cross-shaped pupils, long wavy snow-white hair, very fair skin cracked like porcelain on one cheek with molten gold inside the cracks. No horns. A broken golden cog floats behind his head like a halo, white and gold ceremonial robe with black oil stains at the hem and collar, thin golden cables instead of wings behind the shoulders. Background: pale ivory cathedral with cold white light and falling ash, out of focus.
```

## Мальвекс → heretek-3.png
```
Create a new image, a completely different villain in the same art style, format and framing, sharing no colors, face or hairstyle with the previous one. Character: a brutal warlord, a massive muscular man about 45, shaved head with a tall blood-red mohawk made partly of red cables, tanned grey-brown scarred skin, a big riveted iron jaw replacing his lower face with a grille like a furnace door and orange fire glowing inside, small furious orange eyes under a heavy brow, a torn ear, a branded cog scar on the forehead. Huge asymmetrical rusty armor with chains and hooks, smoke rising from the shoulders. Background: burning battlefield with orange smoke and wrecked airships, out of focus. No text, no letters, no watermark, no frame.
```

## Мальвекс → heretek-4.png
```
Create a new image, a completely different villain in the same art style, format and framing, sharing no colors, face or hairstyle with the two previous ones. Character: a mad young inventor, a thin adult man about 27, wild spiky toxic-green hair, pale skin with faint green veins, a huge manic grin with sharp teeth, wide mismatched eyes with tiny pupils, one acid yellow and one a cluster of three small green lenses, cracked round goggles hanging on the neck. Dirty white-grey surgeon lab coat turned tech-priest robe with teal cog-tooth trim and stains of green ichor, rubber gloves, four thin mechanical spider arms with syringes, saws and pincers spreading from his back, holding a glass jar with a glowing machine heart. Background: dark teal laboratory with green bubbling tanks, out of focus. No text, no letters, no watermark, no frame.
```

## Главное меню → title.png
```
Create a wide landscape image 1536x1024: title screen key art for a video game, no text at all. Style: polished modern anime visual novel art, clean lineart, rich cel shading with large clear shapes, strong rim light, high contrast, dramatic cinematic mood, gothic sci-fi with brass, cogs and wax seals. Scene: an airless rust-colored moon at night, black sky with stars and a huge banded brown planet low behind the horizon. In the upper middle a heavy armored warship hovers on four blazing orange vertical engine jets: a chunky grey hull with orange stripes, brass fuel tanks, gun barrels to both sides. On the horizon gothic forge cathedrals with tall chimneys and small glowing amber windows. In the foreground on the right third, seen from the waist up and looking at the viewer: a confident adult woman, about 27, tech-priestess engineer with copper-orange hair to the shoulders with thin braids and red cables, one natural amber eye and one elegant glowing cyan cybernetic eye in a slim brass ring, brass goggles on her forehead, crimson hooded robe with white stepped trim, the hood is down, high dark collar, slight smile. The left 40 percent of the image is calm and dark, only sky, stars and low dark dunes, because the menu will be placed there. Warm orange light from the engines, cyan accent light. No text, no letters, no logo, no watermark, no frame, no extra characters.
```
