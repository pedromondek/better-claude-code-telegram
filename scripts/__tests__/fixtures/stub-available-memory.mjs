const stubbed = process.env.STUB_AVAILABLE_MEMORY;

if (stubbed !== undefined) {
  process.availableMemory = () => Number(stubbed);
}
