# Make publications from a script

This makes a flyer, checks it and writes a PDF, without a window:

```bash
set -e
pubcraft-cli new blank-letter fair.pubx
pubcraft-cli run fair.pubx \
  design.colors scheme=Bluebird \
  + insert.shape shape=rect x=0 y=0 width=8.5in height=2.4in fill=primary line=none \
  + insert.text_box x=0.5in y=0.6in width=7.5in height=0.9in size=44 color=white "text=Street Fair" \
  + insert.table x=0.5in y=5in width=5in 'cells=Time\tWhat is on\n10:00\tOpening\n12:00\tPuppets' \
  --save > /dev/null
pubcraft-cli check fair.pubx
pubcraft-cli export fair.pubx fair.pdf
```

Names and lists:

```bash
pubcraft-cli run - list.templates
pubcraft-cli run - list.shapes
pubcraft-cli commands insert.text_box
```

One flyer for each row of a list:

```bash
pubcraft-cli run card.pubx merge.load path=people.csv --save
pubcraft-cli export card.pubx cards.pdf merge=true
```

Lengths are points, or have a unit: `1in`, `25mm`, `2.5cm`. Colours are `#rrggbb`, a name, or a place in
the colour scheme such as `primary`, which follows when the scheme changes.

To work on the publication in an open window instead, see [the control channel](../control-protocol.md).
