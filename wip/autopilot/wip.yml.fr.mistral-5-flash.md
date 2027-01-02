# Reasoning

The specification makes `ship.txt` the runtime source. Applying the supplied generator’s link-parsing rules to that file does not reproduce the checked-in `ship.js`: two structural links differ.

# Executive summary

One confirmed inconsistency: the runtime blueprint and generated JavaScript define different ship link topologies.

# Updates

## Runtime blueprint and generated ship have different links

```sh
# file://./../../../gravitle/specifications/autopilot/README.md
# Ship
read gravitle/blueprint/ship.txt directly, and build the particles&links at runtime

# file://./../../../gravitle/blueprint/ship.txt
# Ship — upper armor, connecting row, lower armor
   aa----aa----cc----aa----aa
  /  \  /  \  /  \  /  \
aa----aa----aa----aa----aa----aa

# file://./../../../gravitle/front/starlight/ship.js
# links
{
    a: 5,
    b: 11,
},
{
    a: 6,
    b: 11,
},
{
    a: 6,
    b: 12,
},
{
    a: 7,
    b: 8,
},

# file://./../../../gravitle/generate/blueprint/__init__.py
# Link construction and JS serialization
aci = items[a[0]][a[1]]
bci = items[b[0]][b[1]]
links_detailed.append(
    {
        "a": aci,
        "b": bci,
    }
)

"links": links_detailed,

# Reason
The connecting row in ship.txt contains four `/  \` pairs, producing eight diagonal links between those armor rows; it contains no glyphs connecting upper-right particle 6 to lower particles 11 or 12. The complete text therefore yields 26 links. ship.js contains 28 links, including the additional `(6,11)` and `(6,12)`. Because the generator derives links from the text glyphs and the specification requires runtime construction from that same text, both topologies cannot result from the supplied source.

# Clarification
Should particle 6 be linked to particles 11 and 12? Which file is authoritative when the runtime blueprint and generated artifact differ?
```

# Status
REVIEW