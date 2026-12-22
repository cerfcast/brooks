## Brooks: An Implementation of Specifications Promulgated By the IETF CDNI WG

Brooks is an attempt at implementing the specifications promulgated by the IETF
CDNI working group as a library that CDN operators can use to build
standards-compliant uCDN and dCDNs.

The CDNI working group's goal is to design specifications that

> ... allow the interconnection of separately administered CDNs in support of
> the end-to-end delivery of content from CSPs through multiple CDNs and
> ultimately to end users (via their respective User Agents). (From the
> [IETF](https://datatracker.ietf.org/group/cdni/about/))

Brooks started as a simple attempt to implement the
[Metadata Expression Language (MEL)](https://datatracker.ietf.org/doc/draft-ietf-cdni-metadata-expression-language/)
and has grown from there.

### Status

Currently, Brooks implements at least a small part of the following IETF drafts:

1. MEL
1. Processing Stages
1. Logging Interface
1. Edge Control

Building and using the library is supported on Linux, macOS and Windows. It has
integrations with nginx, Caddy and express for building a standards-compliant
dCDN -- see [below](#dcdn-integrations).

To work properly, such a dCDNI also needs to be able to process CDNI Metadata,
implement the CDNI Request Routing Redirection interface, support the CDNI
Logging Interface, etc. While support for the IETF standards that specify those
formats and interfaces is in Brooks, and users of the library are free to use
that functionality how they please, there is an _example_, standalone utility
(The Brooks Interconnection Server (ICS)) designed to work in conjunction with
the integrations described [below](#dcdn-integrations). Check it out (and its
documentation), at
[github.com/cerfcast/brooks-ics](github.com/cerfcast/brooks-ics).

### Goals

We want Brooks to

1. Be a reliable, correct library implementation of all the specifications
   published by the CDNI WG at the IETF.
2. Provide building blocks for CDN operators that want to build a
   standards-compliant d/uCDN In other words, the goal of Brooks (and its
   related libraries) is to be the [Apache Arrow](https://arrow.apache.org/) of
   CDNI. In the way that Arrow "provide[s] building blocks for a range of use
   cases, including high performance analytics" and serves as the basis for
   "[m]any popular projects ... to ship columnar data efficiently or as the
   basis for analytic engines," we want Brooks to be the basis for efficient,
   correct, and scalable d/uCDN deployments.
3. Be a place to experiment with novel mechanisms for using commodity hardware
   (e.g., GPUs) for processing requests handled by d/uCDNs built using Brooks.

Of course, those goals are all _very_ aspirational at this point!

### Features

The library has optional features that can be enabled/disabled depending on the
environment being used to host the library.

#### dCDN Integrations

The library has built-in integrations with several popular web servers, and more
are coming soon! If you would like to let us know which web servers to
prioritize integrating, please open an
[issue](https://github.com/cerfcast/brooks/issues)!

##### Nginx

Brooks can be built with support for exposing the Processing Stages interpreter
to nginx. Select the `nginx` feature when importing this library to select that
feature. When the `nginx` feature is enabled, the library will configure your
environment for building an Nginx module that uses brooks to handle HTTP
requests/responses according to
[`HostMetadata`](https://datatracker.ietf.org/doc/html/rfc8006). To do that, the
library will

1. clone the Nginx source code into the library's `nginx/nginx` directory.
1. configure the Nginx build system
   - to build the brooks Nginx module, and
   - to install the built `nginx` binary into `nginx/install`.

The brooks Nginx module source code is in `integrations/nginx/module`. A sample
configuration file is also available in that directory.

Additional documentation for this feature is coming soon and will be located in
the [`./integrations/nginx/module`](./integrations/nginx/module/) directory.

<details>
<summary>IWTR.it</summary>

```console
$ LD_LIBRARY_PATH=/path/to/lib/so/ ./sbin/nginx -c conf/brooks.conf
```

</details>

##### Caddy

Brooks can be built with support for exposing the Processing Stages interpreter
to Caddy. Select the `caddy` feature when importing this library to select that
feature. When the `caddy` feature is enabled, the library will configure your
environment for building a version of Caddy that contains a module so that it
will use brooks to handle HTTP requests/responses according to
[`HostMetadata`](https://datatracker.ietf.org/doc/html/rfc8006). To do that, the
library will

1. build some "shim" shared libraries (to solve the chicken/egg build problem
   between the Caddy module and the Brooks Library).
1. use go's build system (and package manager) to build a version of Caddy with
   the module builtin.

The brooks Caddy module source code is in `integrations/caddy/module`.

Additional documentation for this feature is coming soon and will be located in
the [`./integrations/caddy/module`](./integrations/caddy/module/) directory.

<details>
<summary>IWTR.it</summary>

```console
$ LD_LIBRARY_PATH=/path/to/lib/so/ ./caddy run
```

</details>

##### TypeScript/Express

Brooks can be built with support for exposing the Processing Stages interpreter
to code written in [TypeScript](https://www.typescriptlang.org/) and running in
[Deno](https://deno.com/). Select the `express` feature when importing this
library to select that feature. When the `express` feature is enabled, the
library will have interfaces exposed to integrate with the TypeScript libraries
in `integrations/express/`.

Additional documentation for this feature is coming soon and will be located in
the [`./integrations/express`](./integrations/express/) directory.

<details>
<summary>IWTR.it</summary>

```console
$ LD_LIBRARY_PATH=/path/to/lib/so/ deno run brooks-express
```

</details>

### Try It Out

There are a few different ways to try out the library!

#### MEL Explorer

At the heart of Brooks is a compiler, analyzer and interpreter for MEL. In order
to increase awareness about the power and utility of MEL, there is an online
"compiler explorer"[^godbolt] which can be used to explore how MEL expressions
are parsed and analyzed:

[melex.brooks.cerfca.st](https://melex.brooks.cerfca.st)

[^godbolt]: Yes, we are _huge_ fans of [Matt Godbolt](https://xania.org/) and
    the eponymous ~~godbolt.org~~
    [Compiler Explorer](https://www.compiler-explorer.org). Yes, of course we
    named the tool in his honor!

### Documentation

The core of Brooks is a Rust library for parsing and manipulating expressions of
the MEL. The most up-to-date documentation for the library is available online
at

[https://cerfcast.github.io/brooks/brooks_lib/index.html](https://cerfcast.github.io/brooks/brooks_lib/index.html)

### Contributing

The authors of Brooks are proud of the fact that this library is written by
humans, for humans. The authors of Brooks started their work on the library
because of the technical challenges it presented, like all good computer
scientists. But, they continue to work on the implementation because of the
chance it affords them to _meet other people_.

Big or small; PR or issue report: The authors of Brooks would _love to get your
artisanal_ contributions, of any kind![^noai] Whatever _you_ feel comfortable
contributing, we would love to have! If you want to contribute but are unsure
where to start, please file an
[issue](https://github.com/cerfcast/brooks/issues) or contact
[Will Hawkins](mailto:whh8b@obs.cr) -- it'll be great to meet you and have your
expertise.

Open Source is all about community -- we can't wait to have you join the
effort!!

[^noai]: Just to make it abundantly clear: AI-generated contributions of _any_
    kind are not welcome.
