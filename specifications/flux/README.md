# Gravitle - Flux


## Concept
Energy game/simulation


## Tech
- vanilla js
- webgpu
- minimal css
- minimal html


## View
2d from the top


## Principles
Everything is a particle


## Zoom
by default, a size 1 particle fits 1/100 of the smallest screen dimension


## UI
single canvas spanning the whole page
main rendering is on the canvas using webgpu
html elements can be shown on top, for texts, menus and debugging


### mode
mode change should not change the size of the element
the element should be big enough to accomodate all texts



## Style
monospace font
dense
no spacing / margin / padding by default


## V1


### World


#### Elements
4 solar panels
2 batteries 
1 core
3 lights
wires of various length


#### Connections
( 1 panels <-> 1 battery <-> core )
( 3 panels <-> 1 battery <-> core )
(core <-> light ) x 3
battery <-> battery


## Elements
- solar panel: capture energy
    - diameter: 3
- battery: store energy
    - diameter: 5
- wire: conducts energy
    - diameter: 1
- light: consumes energy
    - diameter: 2
- core: the core of the system, at (0,0)
    - diameter: 11
    - also acts as a battery


## Gravity
Everything is free floating lightly, except for the core, which is fixed


## Modes
Top right, list to switch between differen view modes:
- standard
- storage: clearly shows how much each cell has stored
  linear with the max charge
- production / consumption
  useful to find bottlenecks
- temperature

All modes should be clicacble.

No dropdown. Only list of buttons.

Selected is     `✔ <mode>`
non Selected is `  <mode>`

we want a nice alignment


## Simulation Step
Each step is fixed.
We run N step per frame.
Real time has no implication on simulation rate.


## Rules
production should be spread equally

given the same configuration, 1 solar panel should not shut down, while other are producing

link are not directional: energy equalizes throughout the network


## Misc 
- create new files if needed
- keep the code tight, refactor as you go
- use camel_case
- for markdown, no tables. use sections and lists instead
