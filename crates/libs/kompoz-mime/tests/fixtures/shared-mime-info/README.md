kompoz-mime's test databases of the shared MIME info (the feature `shared-mime-info`): two `mime` directories,
`low` (the system's) and `high` (the home's: its `<glob-deleteall/>` and `<magic-deleteall/>` take a type of the lower
one's globs and magic away). Each one's `packages/*.xml` is the source; the other files are what shared-mime-info's
`update-mime-database` (2.5.1) made of it, kept as it wrote them (the per-type XML files and the icons', types' and
XML namespaces' lists left out, which kompoz-mime doesn't read). To make them again after changing a package:

    update-mime-database crates/libs/kompoz-mime/tests/fixtures/shared-mime-info/low
    update-mime-database crates/libs/kompoz-mime/tests/fixtures/shared-mime-info/high

then delete what it wrote besides `mime.cache`, `globs2`, `globs`, `magic`, `aliases` and `subclasses`.
