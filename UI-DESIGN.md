# Neck Flipper: UI design rules

The interface is a thin layer over the game, not a set of pages. `src/ui.rs` holds these tokens and
parts, and screens may use nothing else. A new need means changing the system here first.

## Rules
1. **The world is the screen.** Menus happen where the car is parked, on the real track with real
   physics. No ribbons, bars across the window or decorated backgrounds. The only cards are
   the pictures on the belt.
2. **Show, don't describe.** A name, a number or an icon. No captions, taglines or help lines.
3. **Nothing in front of the road.** While driving, the middle of the window stays empty.
   Only a trick bonus may appear there, briefly.
4. **Say a thing once.** One place for each fact, and nothing for a zero.
5. **One main action,** always bottom right: START, BUY or AGAIN. It is the only large button.

## Tokens
Units are 1/900 of the window height.

| Token | Value | Use |
|---|---|---|
| `XL` `L` `M` `S` | 64, 40, 28, 20 | the only text sizes: headline, title, value, name |
| `EDGE` | 28 | distance from the window edge |
| `GAP` | 12 | space between parts; 6 inside a pair |
| `R` | 6 | the only corner radius |
| `LINE` | 2 | the only border width |
| `LIP` | 5 | the darker edge the main action stands on and sinks into |
| `INK` | #17151a | panels at 80%, text outline |
| `PAPER` | #f6f1e7 | text, icons |
| `DIM` | #a8a29d | anything secondary or unavailable |
| `RED` | #dc3529 | the line under the open tab, warnings |
| `GREEN` | #3f9f35 | the main action |
| `GOLD` | #ffc52e | coins, prices, records, upgrade level |
| `CARD_BLUE` | #4f9cc8 | behind the vehicles on the belt |

One typeface: Ubuntu, condensed, extra bold, with a thin outline over the world.

## Parts
| Part | What it is |
|---|---|
| Button | flat rectangle, one line of text. Dark; green or gold for the main action |
| Icon button | 52 square, same states |
| Meter | one continuous bar with a `LINE` border. Never blocks or segments |
| Vehicle stats | speed, balance, grip, fuel and off-road. A landscape shows gravity, grip, hills and soft ground the same way. Equal lengths are equal ratios, so each upgrade moves a bar the same distance |
| Money | coin or gem icon and a number, no container |
| Coins on the track | the number on the face; copper 5, silver 25 and 50, gold 100 and a larger 500, purple 1000, large red 5000 |
| Jack | a hydraulic jack: a green ram pushes a plate up between two marked rails, with the part standing on the plate. Name and price are the button at its foot |
| Challenge | a dark button: what to do and its pay, the conditions in `DIM`, one meter. Pressing it takes the vehicle and map it needs and drives. Finished ones say DONE in gold and cannot be pressed |
| Mastery | one gold meter with the level on its left and what the next level brings on its right |
| Tabs | one row at the bottom left, without boxes: a picture with its name under it. The open one is bigger, raised and underlined in `RED`; the others are slightly dimmed |
| Choice | a square of paint, or a wheel. What is on the car has a light frame. Moving to one tries it on at once; BUY then keeps it, and it stays free from then on |
| Belt | corners rounded by 14 of 380, just enough to take the edge off; five pictures on a loop that bulges towards you: one in front, two behind it, two behind those. It is small, under the parked car, with an arrow where the cards end at each side |

## Keyboard
Every menu works with the arrow keys and Enter alone. A thin `PAPER` ring marks the current button,
and disappears when the mouse moves. Each screen starts on its most likely choice. On the belt, left
and right turn it, down goes to the tabs, and Enter starts or buys. Esc goes back and never closes the
game. Right from the last jack reaches the main button. The pointer hides while the keyboard is in use.
Anything that throws a run away has to be held. Boosters stand in the order of their keys.

## Swiping
Swiping right, by touchpad or by dragging, brings on the cards from the right. One notch of a mouse
wheel is one card; a touchpad needs a few of its small notches for each further card.

## Motion
| Moment | Response |
|---|---|
| Pointer over | lightens over 80 ms |
| Press, by mouse or key | sinks 3 and springs back |
| Choosing a vehicle | the car drops in and bounces on its own suspension |
| Moving the belt | one position moves every card, on a spring. Cards never animate alone, and slip out from behind the outer ones |
| Buying a vehicle or map | its card swells once and the lock fades |
| Changing map | the world behind dips to dark and comes back as the new one |
| Buying an upgrade | the jack rises to its new level and the car hops |
| Cannot afford it | the button shakes and the money flashes red |
| Earning or spending | the number rolls and swells |
| Low fuel | the meter and can pulse, with a soft two-note warning |
| Coins in a row | each rings higher than the last |
| Hard landing, crash | a short shake; time slows for an instant in a crash |
| Resuming | time picks up over 0.8 s, so hands can get back to the keys |

## Screens
- **Loading:** the only screen before the garage. Your own vehicle on an endless road through your chosen
  landscape, the name, and a bar with a wheel rolling along it while the shop cards are painted. It stays
  at least 2.2 s and opens the garage by itself. There is no main menu and no quit button: the window's own
  close button or Ctrl+Q does that, and Esc in the garage leaves fullscreen.
- **Driving:** fuel meter top left, with the metres to the next can written on it. Top middle, a road
  line shows the next 300 m: the car at the left, the next can and your record sliding towards it.
  Pause is top right. Pedals, dials and boosters stay along the bottom.
- **Garage:** one layout for all six tabs, bottom left, with the main action bottom right.
  The name is on top, the car stands in the world, and the belt or jacks sit below it.
- **Custom:** three rows of choices for the car standing above them: paint, driver, wheels. Until the paint
  shop is unlocked they are dark, with one button across them.
- **Ending:** the stamped photo, the distance, what you earned, and only the tricks you did. Below, the
  vehicle's mastery fills up, and any challenge the run moved. Along the
  bottom, how close your coins are to the next unlock; it opens that card.
- **Pause:** the frozen run, three buttons, and the challenges this run can still move.
