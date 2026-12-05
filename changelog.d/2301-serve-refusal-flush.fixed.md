- `ferrofed serve` prints its `cannot start` line on every configuration
  refusal. When the configuration admitted no caller or its state could
  not be built, the gateway could exit with the configuration refusal code
  before its console thread wrote the line that said why.
