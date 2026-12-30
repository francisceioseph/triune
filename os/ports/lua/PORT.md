# Lua

**Status:** Draft. The interpreter of the language Lua, by Roberto Ierusalimschy, Waldemar Celes and Luiz Henrique de Figueiredo at PUC-Rio, under the [MIT license](LICENSE).

| | |
|---|---|
| Source | https://www.lua.org/ftp/lua-5.4.9.tar.gz |
| SHA-256 of it | `2335b6c582a52654f94612bf10d2f4672805d05329aa6568b1d8cd9e5c6fb8e6`, as lua.org says |
| Version | 5.4.9, of 2026-08-10 |
| Program | `/bin/lua` |

The files are those of `src/`, without `luac.c`, which is another program, `lua.hpp`, which is for C++, and the `Makefile`. `LICENSE` is the text at the end of `lua.h`.

| File | SHA-256 as it came | Changes |
|------|--------------------|---------|
| `lapi.c` | `cd369dc6900a7696ca55ccbd4f50eadfa799b975f34b7afe450e1b859517a56e` | none |
| `lapi.h` | `9522209670086adfbb11379416078a7f4dafe154043e320cd435fa1811aaabfb` | none |
| `lauxlib.c` | `257c287ed4964ec8bb07fe0a1fd1b52b712e4bccd6c889db62f84abb905d6996` | none |
| `lauxlib.h` | `2d9e18e577a6062646268e7f7228264c28bd9b972c186e1af81b8357179c0ab4` | none |
| `lbaselib.c` | `5dc9a64468c1ac31e59066c7d3597eeb8ea4ac8fc19a257a74c431624300b487` | none |
| `lcode.c` | `2cf13c7f8205e9f07c2ccf1fedc3f0f0a05d238c194b176c72cc22b2cc96210e` | none |
| `lcode.h` | `c5ad73fb12fd3e9f6b6a5f37fea5b60e4c09f8a262e9ac3ca85e8e047f745cea` | none |
| `lcorolib.c` | `5408ccec737678d045d421f84a56e1ce03192a42c55440ffef07bec356aaec89` | none |
| `lctype.c` | `3e21ae6a8faab3ed470ae0de19360da6b4e21a0a0f8572f502f7e13d590186f8` | none |
| `lctype.h` | `c800311872ecba642f6d013b290eda83ba6cd8df8061e25cdca1dd4adcbed8b5` | none |
| `ldblib.c` | `349afd63c8be2cb8a522e4a04e9f444b65ed1fc7f4dabba5b4b61fd8c11d0c42` | none |
| `ldebug.c` | `06d065d1f26c29546cc74b61a50267cb70567ae538691f190bf15ca5cd29d308` | none |
| `ldebug.h` | `b0fd38f6461251ec481cf5633d622569cef939067e37cac23331d9f96b601702` | none |
| `ldo.c` | `af1522801876fe267bf2f892caa24209c395459331ac9a1fdf7ad3ed82402a6c` | none |
| `ldo.h` | `a577744f7c773bd91263540a1effefe75d3dfbfc8a9874349844f9a1ddae8d52` | none |
| `ldump.c` | `3c05402c5e282e06c2218f2469b1f38e1b84c783b9387aec7740c60b287d82c9` | none |
| `lfunc.c` | `38809428b76fafa79db9f65b7248cc0c02c9b696e7410fc4ab1699940768f1b2` | none |
| `lfunc.h` | `81dc02d55ae8000461ab90bb9689d2600ba51f2ea9ac9fb019386995c07e3e4a` | none |
| `lgc.c` | `caa4df2eccfae0899686d1aed3f2bad91184de3bd12176fdfead91147f704e0b` | none |
| `lgc.h` | `c83d3b8e31345c0aacd37442954a7f2434312ee48f98a8b9ae4fc8aad26d0c99` | none |
| `linit.c` | `3578568e27b9c1e2f4a7f9a53fdb4bc8ac095db75cc86e966bb1deec2792158e` | none |
| `liolib.c` | `bd3176d1c5d30d61fdfc2aa17d7af0819f2da51694942a24b6c185ef797f0060` | none |
| `ljumptab.h` | `6c3e9858b9dad03ccd61445ab0bff0eb6ddfa5e731e044f93350fe6c6b2ad8d5` | none |
| `llex.c` | `5cfbaabf3dc0d75835aaafc37fcd87a92f3dba451e002732747b602fda122958` | none |
| `llex.h` | `5ce0302528260ed6a40ec3ebf5e27d3bc108242d9dca57e8cdbe80fe34e13410` | none |
| `llimits.h` | `d588bdac3c8e1adc88df3dc92c950a1bfa29663d15f9221f58e2aa553b05a422` | none |
| `lmathlib.c` | `da5c7d74cffce22f0a9eb468e6e7e80b543ea6bec5c21aefb8cf285a3556722a` | none |
| `lmem.c` | `6154c2865bec97e61a92d8284be7e8ba21818f6edc95f5d72adb5dcf3e9532ca` | none |
| `lmem.h` | `8318a170a1d4bf21c3cb4deb1f8661f1dc7cf4eb688e4ec9a1e7ea16bfc3b5cf` | none |
| `loadlib.c` | `f21cafa3258669d6f8c4f09195c654a4a588ab402f5e976c731918658b747a5b` | none |
| `lobject.c` | `7a9748e38c52e45bc468cae74ccea08b98f8c53a523c1b0f9a117e5cf162c921` | none |
| `lobject.h` | `8539beae7dd9a08efc09b04d64c09663e9afc0f2ad342abc612bb000c0c9be70` | none |
| `lopcodes.c` | `bdc9d39fd8bf1a350c0249f726c5f61bef64b122b93a0fbc172b0328dc01f594` | none |
| `lopcodes.h` | `b3f511933be3039a4b92ba79601b2e5daf75b34f268bfc757adf3e24ea4f1ec9` | none |
| `lopnames.h` | `fbdbebc96b136efc6165cba1ac2b311b0c52413aaef59ae9ec750748f13c9e9a` | none |
| `loslib.c` | `474f2a3ee7ca8083e4552177da426ea159be82b4b34f3bd2151239810b57bb0e` | none |
| `lparser.c` | `e24f9e869afd690749404b3075fd82efaf3af882a13a131b612c6ff28e052a8c` | none |
| `lparser.h` | `68c34ef2d6e5a227f7cff18436a42c6739b1470ce12f059f168d9bb69fc8d49c` | none |
| `lprefix.h` | `626785d4eda75e9435f0ac21a780ae3b11f8b27dc36934e637a5c2305f906531` | none |
| `lstate.c` | `e5f3b17104f6764bad609d18ce8f3008a87731491a41cb78b79aed78777c21d8` | none |
| `lstate.h` | `8816454aa1df7c6cb1bc6366ca163b575e259e36497b75db354c572a81836cee` | none |
| `lstring.c` | `b6162f3a65735a902911ffafcafe1db0994c3b0df441581dcbb04dca6bc0b71d` | none |
| `lstring.h` | `a8cb0d737276f6a41071a0776ee1d8aa13cf02fa7c79ea096d202b14ea792e31` | none |
| `lstrlib.c` | `d386f8bbb75d5ef7b04c8ca9e747ff256525a9546bb6ff01c788b912b6995aa6` | none |
| `ltable.c` | `27a711276b1e22aaea3b9182e2d17693f598cfe9bc7fd203c05d400df6673853` | none |
| `ltable.h` | `1c8736b87aa408ef2afebfe693f46ae5424d658d798fb2a8a88b6868cf5569b5` | none |
| `ltablib.c` | `3d430a6f9cde66d0b791444c6164e7559ccf62b7cdc3a6325882408c6806e26c` | none |
| `ltm.c` | `7cbe645ed7e1161d31eb32ea467d8220b592c0acfa6107f0194487f0ddbf954b` | none |
| `ltm.h` | `5b2f6e59951edeef6e71bebe5ac4351f4b3602ee0461729308b80dcee8cea910` | none |
| `lua.c` | `ee7b72f64fa489d3e5393494f09c2517f5bdceb43f768c087a9ced74060af254` | none |
| `lua.h` | `06138352a12f0710bc214eb3a2e134889979cadc9a7a761a4e43dafa926419af` | none |
| `luaconf.h` | `af243c94bee6d2601383e8b65ed66a0d1b4ab3b7418ff903fcd0679912160e3a` | one, see below |
| `lualib.h` | `4ea0f67d3e467f5d6a327616e22a3c2da8e03d47a3c3660916275f2842f521ea` | none |
| `lundump.c` | `7f7b078026e162161d402feba73a69cbe66a98558ec0745a445a595f42eac688` | none |
| `lundump.h` | `1137c0c9d8654ce223374d21c52a599fd1cc1ccb869801f87a27238a7bf55e8e` | none |
| `lutf8lib.c` | `441251bdf176e066e60a36735594f0cb92c067143fed32e373949bdb65a52866` | none |
| `lvm.c` | `7df5095ee2f6c88162d3536afb1fa04527b98fa3265cb579fc9aa6dcf05606de` | none |
| `lvm.h` | `aba601b887236d5e135392e0c49370df3b5a9ac5c66ab2d44156b3244f2dcef3` | none |
| `lzio.c` | `fba61ceeeb257a3fe5f63310f21e14fc26c4be647583dcf8e74cbc7fb7e43e8a` | none |
| `lzio.h` | `9673f62eac2d0fe3010f9d23148be7b8113319fdf4c4490015cd9feae2ecaad4` | none |

## Changes

- **`luaconf.h`** defines `LUA_USE_POSIX` if `__triune__` is defined. The `Makefile` of Lua does this with an option of the compiler. With it `io.popen` works, temporary files are made with `mkstemp`, and Ctrl-C stops a program through `sigaction`.

## Using it

```text
/home/me $ lua
Lua 5.4.9  Copyright (C) 1994-2026 Lua.org, PUC-Rio
> 0.1 + 0.2
0.3
> 2^0.5
1.4142135623731
```

An integer of Lua has 64 bits and a number with a fraction is a `double`, as everywhere: both are done in software here ([ADR-0095](../../../docs/adr/0095-floating-point-in-software.md)). Two things differ from Linux:

- `require` finds modules in Lua, and none in C: programs here cannot load code at run time.
- A function that calls itself without end stops with `not enough memory`, not with `stack overflow`: Lua lets its stack grow to a million values, which are more than the memory of the machine.

The programs [language.lua](../../tests/ports/language.lua) and [system.lua](../../tests/ports/system.lua) write the same here as with the same sources on Linux.
