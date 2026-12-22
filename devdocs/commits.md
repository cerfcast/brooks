## Brooks Commit Messages

These are the patterns that we _try_ to follow in the Brooks library when
writing commit messages. We believe that they generally adhere to the best
practices. If you find something that we could be doing better, please let us
know!

### Headline

The headline of the commit should follow the format

```
[area1, area2, ... area_n] Short Description
```

where `area_i_` is the name of an area of the Brooks code base:

- mel: All MEL-related code.
- ci: All CI-related code and configuration.
- logging: All code related to CDNI Logging Interface.
- hmds: All code related to the Host Metadata Server.
- common: Code common to all systems (usually utilities).
- docs: All changes related to documentation.
- cdni: All code related to CDNI per se and not a particular part.
- dcdn: All code related to the use of Brooks as a dCDN (including integrations
  with webservers).
- metadata: All code related to parsing/verifying CDNI metadata.
- imdi: All code related to interpreting CDNI metadata (in the course of
  processing like a dCDN).

  **More to be added.**
