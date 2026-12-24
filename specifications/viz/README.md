# Gravitle - Viz


## CSS
simple, no margin, no padding, monospace, no border

input:
    no element highlight when focused
    we keep the text highlight

dark mode

we use flexbox, not grid


## HTML/JS
prefer `innerHTML` function
we want to make it easy to edit html inside .js code


## UI
main layer:
    left:
        top:
            left:  canvas, showing the current rendering
            right:
                button_1: toggle on/off for shape debug
                        shows the coutour of each particles 
                        shows the each segment
                        shows a cross at the center of each particle
                button_2: toggle on/off boosters firing
                        on by default
                        it's not about showing the bosster (we always show them)
                        it's about showing the fire behind or not
                {exhaust params}
                {custom params}
        middle: buttons, to pick the blueprint
        bottom: 
            left:  textarea, to edit the current blueprint shape
            right: textarea, to edit the current blueprint size
    right:
        top top:        buttons, to pick the wgsl renderer
        top to bottom:  textarea, to edit the current renderer
        bottom:         status & debug info -- fixed height ~ 10lines
hovering:
    top-left: fps counter


### Params
Each param is made of
top: label
bot:
    top: 
        left:
            top:  `++` `+`
            down: `--` `-`
        right:
            <input>
    bot:
        left:
            top:  `++` `--`: zoom in/out the slider window
            down: `<-` `->`: move left/right the slider window
        right:
            <slider>

++:  x1.10 (+10%)
+:   x1.01 (+1%)


```html
<div class="param">
    <label>{label}</label>
    <div>
        <div>
            <div>
                <button>++</button>
                <button>+</button>
            </div>
            <div>
                <button>--</button>
                <button>-</button>
            </div>
        </div>
        <input>
    </div>
    <div>
        <div>
            <div>
                <button>++</button>
                <button>--</button>
            </div>
            <div>
                <button><-</button>
                <button>-></button>
            </div>
        </div>
        {slider}
    </div>
</div>
```


## Server
python via uv
live reload


## Blueprint translater
txt to js


## Config

### Render ratio
Physical size is different from rendered size.

link_render_ratio:     controls the size of the render disk for links
particle_render_ratio: controls the size of the render disk for particles


## Render engine
WebGPU


### Size
Links are of size 10 by default
two particles of size 10 linked together should barely touch


### Light
Light from headlight should be rendered under armor


### Link
The link is made of the dominant material.
eg:
    particles: core----copper
    link_priority: core, copper
    link_material: core
    circles shown: core, core(link), copper


### Booster
booster should be animated as if firing
the firing of the boosters are not physical particles 
it's a visual effect


### Styles


#### General
armor:      #aaf
headlight:  #aaf
core:       #ffa
booster:    #fa0


#### 001
closest possibe to starlight/draw_particles

bosters exhaust should be animated 


#### 002
shadows


#### 004
colorfoul
hypnotic fuzzy background
colors should flow between linked particles
no clear particle demarcation

colors should still make sense with regards to materials used
there should be some uniformity

there should be a clear pattern to the movement


#### 005
simplest


#### 03x
merge colors with a gradient

we don't want strict circles, we want each particle to flow into each other


## Misc
For scripts, we prefer full path for the execution command:
good: $HOME/github.com/loicbourgois/gravitle/viz/server/main.sh
bad:  ./server/main.sh
