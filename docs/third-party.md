# Third-party notices

nebo's own code is MIT (see [LICENSE](https://github.com/dmitryduev/nebo/blob/main/LICENSE)). It embeds
data, and in one place table values, from other people's work.
[data.md](https://github.com/dmitryduev/nebo/blob/main/docs/data.md) says what came from where; this page
reproduces the notices that those licences ask to travel with the material.

The Rust crates it is built from (ratatui, crossterm, sgp4, chrono and what they bring along; `cargo tree`
has the list for your platform) are MIT or Apache-2.0, but for one under the Zlib licence and one that
carries Unicode's data licence. They are not reproduced here: their notices are in their sources. The
release archives carry this page beside the program, so the notices below travel with it.

## d3-celestial (class, magnitude, size and NGC number of the Messier objects)

<https://github.com/ofrohn/d3-celestial>, `data/messier.json`

```
Copyright (c) 2015, Olaf Frohn
All rights reserved.

Redistribution and use in source and binary forms, with or without modification, are permitted provided that the following conditions are met:

1. Redistributions of source code must retain the above copyright notice, this list of conditions and the following disclaimer.

2. Redistributions in binary form must reproduce the above copyright notice, this list of conditions and the following disclaimer in the documentation and/or other materials provided with the distribution.

3. Neither the name of the copyright holder nor the names of its contributors may be used to endorse or promote products derived from this software without specific prior written permission.

THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS "AS IS" AND ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE ARE DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT HOLDER OR CONTRIBUTORS BE LIABLE FOR ANY DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL DAMAGES (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR SERVICES; LOSS OF USE, DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER CAUSED AND ON ANY THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY, OR TORT (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE OF THIS SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.
```

## soniakeys/meeus (the values of the lunar series in `src/moon.rs`)

<https://github.com/soniakeys/meeus>, `v3/moonposition/moonposition.go`

```
Copyright 2018 Sonia Keys

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```

## IAU Catalog of Star Names (the proper names of the stars)

IAU Division C Working Group on Star Names, <https://www.iau.org/public/themes/naming_stars/>, the list of
2022-04-04. Used under Creative Commons Attribution, as the IAU releases what it produces: free to use as
long as the source is mentioned. The names are the list's own; 411 of them were joined to nebo's star list
by catalogue number.

## ConstellationLines (the constellation figures)

Copyright (c) 2005-2026, Marc van der Sluys, <https://hemel.waarnemen.com>. Used under the Creative Commons
Attribution 4.0 International licence, <https://creativecommons.org/licenses/by/4.0/>. The star numbers were
converted from the Bright Star Catalogue's to indices into nebo's own list; the figures are unchanged.

## GeoNames (the city list)

<https://www.geonames.org>. Used under the Creative Commons Attribution 4.0 International licence,
<https://creativecommons.org/licenses/by/4.0/>. Reduced to name, country, region, latitude and longitude of
the cities of 50,000 people or more and the capitals.

## SIMBAD (the positions of the Messier objects)

This work has made use of the SIMBAD database, operated at CDS, Strasbourg, France (Wenger et al. 2000,
A&AS 143, 9). SIMBAD is offered under the Open Database License; nebo carries 110 of its positions.
