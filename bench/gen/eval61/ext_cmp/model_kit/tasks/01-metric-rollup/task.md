# Task 01: Sensor Telemetry Rollup

Read sensor readings from standard input. Each non-empty line has three whitespace-separated fields:

    TIMESTAMP DEVICE VALUE

where `TIMESTAMP` is a non-negative integer, `DEVICE` is a non-empty ASCII identifier without spaces, and `VALUE` is a signed 64-bit integer. Ignore blank lines.

For each distinct device, compute:
- `count`: number of readings
- `min`: minimum value
- `max`: maximum value
- `avg`: integer average: `sum / count` rounded toward negative infinity (`-7 / 2` gives `-4`)

Output one line per device, sorted lexicographically (ASCII byte order) by `DEVICE`:

    DEVICE count=<count> min=<min> max=<max> avg=<avg>

If there are no readings, print `EMPTY`.

The sum of the values of each device fits in a signed 64-bit integer.
