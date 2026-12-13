# Third-party notices

The cursor drag rotation, elastic return and medal reveal in `src/overlay/`
are adapted from the following sources.

- osu!lazer `MenuCursorContainer.cs`: https://github.com/ppy/osu/blob/master/osu.Game/Graphics/Cursor/MenuCursorContainer.cs
- osu!lazer [MedalAnimation](https://github.com/ppy/osu/blob/master/osu.Game/Overlays/MedalAnimation.cs) and [DrawableMedal](https://github.com/ppy/osu/blob/master/osu.Game/Overlays/MedalSplash/DrawableMedal.cs)
- osu-framework `DefaultEasingFunction.cs`: https://github.com/ppy/osu-framework/blob/master/osu.Framework/Graphics/Transforms/DefaultEasingFunction.cs
- osu-framework `Interpolation.cs`: https://github.com/ppy/osu-framework/blob/master/osu.Framework/Utils/Interpolation.cs

Copyright (c) 2025 ppy Pty Ltd <contact@ppy.sh>.

MIT License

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

## Achievement artwork

Curosu embeds the following original osu! 2× medal artwork from ppy unchanged.

- [Hamster Wheel](https://assets.ppy.sh/medals/web/all-secret-hamsterwheel@2x.png) in `assets/hamster-wheel.png`
- [Cyclone](https://assets.ppy.sh/medals/web/osu-skill-cyclone@2x.png) in `assets/cyclone.png`
- [Courier Catapult](https://assets.ppy.sh/medals/web/all-secret-couriercatapult@2x.png) in `assets/courier-catapult.png`

The artwork for Are You Afraid Of The Dark? in `assets/medals/flashlight.png`
adapts ppy's [Flashlight 2× medal](https://assets.ppy.sh/medals/web/all-intro-flashlight@2x.png).
The Curosu pointer replaces the hit circle in front of the flashlight.

Unlocks are local to Curosu. These adaptations do not award medals on osu! profiles.

## Achievement sound

`assets/medal-get.wav` is ppy's original [osu!lazer medal unlock sound](https://github.com/ppy/osu-resources/blob/master/osu.Game.Resources/Samples/MedalSplash/medal-get.mp3),
decoded from MP3 to PCM WAV. The sound is distributed under
[CC BY-NC 4.0](https://creativecommons.org/licenses/by-nc/4.0/). See the
[upstream licence and disclaimers](https://github.com/ppy/osu-resources/blob/master/LICENCE.md).

## Settings sidebar icons

The six PNGs in `assets/settings/` come from ppy Pty Ltd's
[osu! icon collection](https://github.com/ppy/osu-resources/tree/master/osu.Game.Resources/Textures/Icons).
They are [`Editor/select.png`](https://github.com/ppy/osu-resources/blob/master/osu.Game.Resources/Textures/Icons/Editor/select.png),
`audio.png`, `settings.png`, `crown.png`, `user-interface.png` and `graphics.png`.
Curosu stores the original PNGs unchanged and scales and tints them at runtime.
The icons are distributed under [CC BY-NC 4.0](https://creativecommons.org/licenses/by-nc/4.0/).
See the [upstream licence and disclaimers](https://github.com/ppy/osu-resources/blob/master/LICENCE.md).

## tiny-skia and tiny-skia-path

Curosu uses [tiny-skia and tiny-skia-path](https://github.com/RazrFalcon/tiny-skia)
0.11.4 to draw the animated arrow. Both crates use the BSD 3-Clause License.

Copyright (c) 2011 Google Inc. All rights reserved.
Copyright (c) 2020 Yevhenii Reizner All rights reserved.

Redistribution and use in source and binary forms, with or without
modification, are permitted provided that the following conditions are
met:

  * Redistributions of source code must retain the above copyright
    notice, this list of conditions and the following disclaimer.

  * Redistributions in binary form must reproduce the above copyright
    notice, this list of conditions and the following disclaimer in
    the documentation and/or other materials provided with the
    distribution.

  * Neither the name of the copyright holder nor the names of its
    contributors may be used to endorse or promote products derived
    from this software without specific prior written permission.

THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS
"AS IS" AND ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT
LIMITED TO, THE IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR
A PARTICULAR PURPOSE ARE DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT
OWNER OR CONTRIBUTORS BE LIABLE FOR ANY DIRECT, INDIRECT, INCIDENTAL,
SPECIAL, EXEMPLARY, OR CONSEQUENTIAL DAMAGES (INCLUDING, BUT NOT
LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR SERVICES; LOSS OF USE,
DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER CAUSED AND ON ANY
THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY, OR TORT
(INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE
OF THIS SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.
