# ELK / EasyLighting BLE protocol

Reconstructed from `LightsSmart 2.0.1` (`com.szelk.ledlamppro`) and verified
against a real `ELK-BLEDOM` controller. All multi-byte values are big-endian in
the sense that they are simply single bytes; there are no numeric fields larger
than one byte except where noted.

## GATT profile

| Role | UUID |
| --- | --- |
| Service | `0000fff0-0000-1000-8000-00805f9b34fb` |
| Command / value | `0000fff3-0000-1000-8000-00805f9b34fb` (read, write-without-response) |
| Status notify | `0000fff4-0000-1000-8000-00805f9b34fb` (notify, not present on every clone) |
| Device name | `00002a00-…` (standard GAP, e.g. `ELK-BLEDOM`) |

Many controllers do not advertise a name and do not put `fff0` in the
advertisement, so discovery normally has to fall back to "the only device in
range" or an explicit address.

## Frame formats

### E1 (direct connect)

```text
offset  0     1     2     3     4     5     6     7     8
       7E   len   cmd   p0    p1    p2    p3    p4    EF
```

* The payload area is pre-filled with `FF FF FF FF 00`.
* Parameters are copied over it starting at offset 3, at most five bytes.
* `len` is computed per command (`E1Achieve.protocolLen`): `4` for
  `BRIGHTNESS`, `6` for `DATA_TIME`, `7` for everything else.
* A device may override `len` (`getLenField`) but only for the
  `TWO_WIRE_EIGHT_FEATURE` family; ordinary ELK-BLEDOM units use the defaults.

### E2 (used for a few queries)

```text
8E  <params.len()+1>  <cmd>  <params…>
```

No trailer.

### Timer frames

`E1TimerAchieve` builds a variant without the `FF` filler:

```text
7E  <cmd>  <params…>  00  EF
```

## Commands

`AppConstant.ElkCMD`:

| Name | Byte | Used for |
| --- | --- | --- |
| `BRIGHTNESS` | `0x01` | brightness |
| `SPEED` | `0x02` | effect speed |
| `MODE` | `0x03` | effects, mic/music style |
| `ON_OFF` | `0x04` | power (per channel) |
| `COLOR` | `0x05` | RGB / warm-cool / mono |
| `MIC` | `0x06` | microphone sensitivity |
| `MIC_ON_OFF` | `0x07` | also the header of DIY scene frames |
| `PHONE_MAI_RHYTHM` | `0x08` | drum / beat frame |
| `SET_SERIAL_PORT_BAUD_RATE` | `0x0B` | baud rate |
| `TIMER` | `0x0D` | timer |
| `HUMAN_SENSOR` | `0x12` | presence sensor |
| `BIND` | `0x13` | bind |
| `SET_GROUP` | `0x14` | group |
| `SPILED_PARAM` | `0x21` | pixel count |
| `SYMPHONY_COLLAPSE_MODE` | `0x22` | collapse mode |
| `SET_COPPER_WIRE_MODE` | `0x23` | copper-wire mode |
| `SET_SCENE` | `0x31` | built-in scene |
| `START_SET_SCENE_DIY` | `0x32` | DIY scene begin |
| `SET_SCENE_DIY_COLOR` | `0x33` | DIY scene colour |
| `END_SET_SCENE_DIY` | `0x34` | DIY scene end |
| `GET_SCENE_DIY` | `0x36` | DIY scene read |
| `GET_SET_SCENE_DIY_FOR_LIGHT_STRIP` | `0x37` | strip DIY read |
| `STOP_PLAY` | `0x80` | stop playback |
| `SEQ` | `0x81` | line order |
| `TIMER_SWITCH` | `0x82` | per-slot timer |
| `DATA_TIME` | `0x83` | push clock |
| `INFO` | `0x84` | info query (E2) |
| `PAIRED_HOST` | `0x88` | pairing |
| `MULTI_TIMER_SETTING` | `0x89` | multi-timer write |
| `MULTI_TIMER_READ` | `0x8A` | multi-timer read |
| `LOCK_HOST` | `0x8C` | host lock |
| `SET_APP_TYPE` | `0xEA` | app type/version |
| `DIY_FUNCTION` | `0xFD` | DIY function |
| `COLORFUL_SYNC_LAMP_PENETRATE` | `0xFF` | sync-lamp passthrough |

## Packet examples

The app's `appType = 0x02`, `appVersion = 0x01`.

| Action | Packet |
| --- | --- |
| Power on | `7E 07 04 FF 00 01 02 01 EF` |
| Power off | `7E 07 04 00 00 00 02 01 EF` |
| Power on channel 1 (RGB) | `7E 07 04 FF 01 01 02 01 EF` |
| Brightness 200 | `7E 04 01 C8 00 FF 02 01 EF` |
| Channel 2 brightness 200 | `7E 04 01 C8 02 FF 02 01 EF` |
| RGB `#00FF00` | `7E 07 05 03 00 FF 00 10 EF` |
| RGB audio frame | `7E 07 05 03 00 FF 00 20 EF` |
| Warm/cool (w=128,c=64) | `7E 07 05 02 80 40 02 01 EF` |
| Monochrome 100 | `7E 07 05 01 64 FF 02 01 EF` |
| Effect 138 (7-colour cross fade) | `7E 07 03 8A 03 FF FF 00 EF` |
| Speed 80 | `7E 07 02 50 FF FF FF 00 EF` |
| Scene 1 (sunrise) | `7E 07 31 01 07 FF FF 00 EF` |
| Mic sensitivity 50 | `7E 07 06 32 FF FF FF 00 EF` |
| Mic rhythm 128 | `7E 07 03 80 04 FF FF 00 EF` |
| Music rhythm 128 | `7E 07 03 80 05 FF FF 00 EF` |
| Drum frame (v=64, i=0) | `7E 07 08 40 00 FF FF 00 EF` |
| Collapse mode on | `7E 07 22 01 FF FF FF 00 EF` |
| Line order 0,1,2 | `7E 07 81 00 01 02 FF 00 EF` |
| App type | `7E 07 EA 02 01 FF FF 00 EF` |
| Push clock 01:02:03, Sunday | `7E 06 83 01 02 03 00 00 EF` |
| Info query | `8E 05 84 FF FF FF FF` |
| Multi-timer read | `7E 8A 00 00 EF` |
| Timer slot 0 query | `7E 07 82 FF FF FF 00 00 EF` |
| Timer slot 0 set 22:30 on, weekdays | `7E 07 82 16 1E 00 00 XX EF` |
| Lock host | `7E 04 8C 02 06 FF FF 00 EF` |
| Paired host | `7E 04 8F 01 03 FF FF 00 EF` |

Notes:

* The `len` byte is ignored by most clones; the app-faithful values are shown.
* RGB colour uses selector `3`; `0x10` vs `0x20` in the last byte marks
  user-selected vs audio-driven colour.

## Built-in effects (`ELKRGBMode`, selector 3)

| Byte | Name | Label |
| --- | --- | --- |
| `80` | STATIC_RED | Static Red |
| `81` | STATIC_BLUE | Static Blue |
| `82` | STATIC_GREEN | Static Green |
| `83` | STATIC_CYAN | Static Cyan |
| `84` | STATIC_YELLOW | Static Yellow |
| `85` | STATIC_PURPLE | Static Purple |
| `86` | STATIC_WHITE | Static White |
| `87` | THREE_COLOR_JUMP | Three Color Jumping Change |
| `88` | SEVEN_COLOR_JUMP | Seven Color Jumping Change |
| `89` | THREE_COLOR_GRADIENT | Three Color Cross Fade |
| `8A` | SEVEN_COLOR_GRADIENT | Seven Color Cross Fade |
| `8B` | RED_GRADIENT | Red Gradual Change |
| `8C` | GREEN_GRADIENT | Green Gradual Change |
| `8D` | BLUE_GRADIENT | Blue Gradual Change |
| `8E` | YELLOW_GRADIENT | Yellow Gradual Change |
| `8F` | CYAN_GRADIENT | Cyan Gradual Change |
| `90` | PURPLE_GRADIENT | Purple Gradual Change |
| `91` | WHITE_GRADIENT | White Gradual Change |
| `92` | RED_GREEN_GRADIENT | Red Green Cross Fade |
| `93` | RED_BLUE_GRADIENT | Red Blue Cross Fade |
| `94` | GREEN_BLUE_GRADIENT | Green Blue Cross Fade |
| `95` | SEVEN_COLOR_STROBE | Seven Color Strobe Flash |
| `96` | RED_STROBE | Red Strobe Flash |
| `97` | GREEN_STROBE | Green Strobe Flash |
| `98` | BLUE_STROBE | Blue Strobe Flash |
| `99` | YELLOW_STROBE | Yellow Strobe Flash |
| `9A` | CYAN_STROBE | Cyan Strobe Flash |
| `9B` | PURP_STROBE | Purple Strobe Flash |
| `9C` | WHITE_STROBE | White Strobe Flash |
| `9D` | SUNRISE_EFFECT | Sunrise |
| `9E` | SUNSET_EFFECT | Sunset |
| `9F` | CURRENT_COLOR_STROBE | Current Color Strobe |
| `A0` | TRUE_THREE_COLOR_GRADIENT | True Three Color Cross Fade |
| `A1` | THREE_COLOR_STROBE | Three Color Strobe Flash |
| `A2` | SEVEN_COLORED_BREATH | Seven Color Breath |
| `AD` | CURRENT_COLOR_GRADIENT | Current Color Gradual Change |
| `AE` | CURRENT_COLOR_STROBE2 | Current Color Strobe 2 |
| `AF` | RANDOM_RHYTHM | Random Rhythm |

## Microphone rhythm styles (`ELKMicRhythmMode`)

| Byte | Name | Selector |
| --- | --- | --- |
| `80` | SEVEN_COLOR_GRADIENT | `MODE` + `04` |
| `81` | MONOCHROME_GRADIENT | `MODE` + `04` |
| `82` | SEVEN_COLOR_STROBE | `MODE` + `04` |
| `83` | SEVEN_COLOR_FLASH | `MODE` + `04` |

The phone-playback variant uses the same values with selector `05`.

## Built-in scenes (`ELKSymphonyScene`, `SET_SCENE` + `07`)

`1` Sunrise, `2` Sunset, `3` Birthday, `4` Candlelight, `5` Fireworks,
`6` Party, `7` Dating, `8` Starry Sky, `9` Romantic, `10` Disco, `11` Rainbow,
`12` Movie, `13` Christmas, `14` Flowing, `15` Sleeping, `16` Ocean,
`17` Forest, `18` Reading, `19` Working, `20` Dazzle, `21` Gentle,
`22` Wedding, `23` Snow, `24` Fire, `25` Lightning, `26` Valentine's Day,
`27` Halloween, `28` Warning, `150` Time Machine, `152` Time Machine 2,
`154` Meteor, `155` Meteor 2, `156` Fireworks Show.

## Timers

### Single slot (`TIMER_SWITCH`, `0x82`)

Write:

```text
7E 07 82 <hour> <minute> 00 <on_off> <weekday_mask> EF
```

* `on_off`: `00` = switch on, `01` = switch off.
* `weekday_mask`: bit 0 = Sunday … bit 6 = Saturday; `0x7F` = every day.
* Query a slot by sending `7E 07 82 FF FF FF <slot> 00 EF` and reading
  `fff3`; the reply uses the same layout.

### Multi-timer (`MULTI_TIMER_SETTING` `0x89` / `MULTI_TIMER_READ` `0x8A`)

```text
7E <89|8A>  <record>×N  <N>  00  EF
```

Each record is 8 bytes:

| Offset | Meaning |
| --- | --- |
| 0 | weekday mask |
| 1 | hour |
| 2 | minute |
| 3 | function |
| 4-6 | instruction 1..3 |
| 7 | light level / target |

Reading is done with `7E 8A 00 00 EF` followed by a read of `fff3`.

### DIY scenes

`setColorfulDIY` reuses the `MIC_ON_OFF` byte as a length and a `0xDE` marker:

```text
7E 07 DE <light> <speed> <effect> <save> <count>  (<r> <g> <b>)×count  (FF FF FF)×padding  EF
```

`effect`: `0` static, `1` breathe, `2` strobe, `3`-`6` flow variants.
Always padded to exactly 16 colour slots.

### Client-side effects (police, ambulance, fire)

The police/ambulance/fire strobes are not firmware modes. They are generated on
the computer and streamed as ordinary audio-tagged colour frames:

```text
7E 07 05 03 <r> <g> <b> 20 EF
```

at roughly 30 frames per second. Each effect is a function from time to colour,
so the same pattern works on every clone regardless of the built-in effect
table. `off` is simply `00 00 00`; there is no separate "blank" command. Keep
the connection paced (`--pace` / the internal 8 ms stream pause) so writes are
not dropped.

Users can define their own pattern with `COLOUR:MILLISECONDS` steps, e.g.
`red:100,off:80,blue:100,off:80`, which the CLI repeats until stopped.

## Reading values back

The controller keeps the last value written to `fff3` in that characteristic.
So a `read` of `fff3` returns either:

* the **model string** (the characteristic's initial value, e.g.
  `DGYH96K0R44R24V104`) — readable only until the first command overwrites it,
* or the most recent status frame (timer replies, etc.).

Useful consequence: query a timer, then read `fff3` to get its reply without
needing notifications. `fff4` notifications are frequently disabled
("write not permitted" when subscribing), so polling reads is the portable
approach.
