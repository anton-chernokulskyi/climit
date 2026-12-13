# Only accept stable assets named by the maintainer's signed manifest.
require "openssl"
require "fileutils"
directory = ARGV.fetch(0)
sums = File.binread(File.join(directory, "SHA256SUMS"))
signature = File.binread(File.join(directory, "SHA256SUMS.sig"))
key = OpenSSL::PKey.read(File.read(File.join(__dir__, "checksums.pem")))
abort "Invalid signature" unless key.verify("SHA256", signature, sums)
hashes = {}
sums.each_line do |line|
  match = /\A([0-9a-f]{64})  ([a-zA-Z0-9._-]+)\n\z/.match(line)
  abort "Malformed manifest" unless match && !hashes.key?(match[2])
  hashes[match[2]] = match[1]
end
versions = hashes.keys.map { |f| f[/\AClimit-(\d+\.\d+\.\d+)-macOS-universal-brew\.zip\z/, 1] }.compact
abort "Expected one stable version" unless versions.length == 1
version = versions.first
if File.exist?("Casks/climit.rb")
  old = File.read("Casks/climit.rb")[/version "([\d.]+)"/, 1]
  abort "Refusing downgrade" if Gem::Version.new(version) < Gem::Version.new(old)
end
repo = "https://github.com/anton-chernokulskyi/climit"
base = "#{repo}/releases/download/v#{version}"
archive = "Climit-#{version}-macOS-universal-brew.zip"
cask = <<~RUBY
  cask "climit" do
    version "#{version}"
    sha256 "#{hashes.fetch(archive)}"

    url "#{base}/#{archive}"
    name "Climit"
    desc "Monitor AI usage and keep handoffs in the menu bar"
    homepage "#{repo}"

    preflight_steps do
      run "/bin/test", args: ["!", "-e", "{{HOMEBREW_PREFIX}}/opt/climit-cli/bin/climit"]
    end

    app "Climit.app"
    binary "#{'#{appdir}'}/Climit.app/Contents/MacOS/climit"

    uninstall quit: "com.anton-chernokulskyi.climit"

    caveats do
      <<~EOS
        This build is not notarized by Apple. macOS may block it.
        Before removal, uninstall any Climit hooks and disable launch at login.
      EOS
    end
  end
RUBY
formula = <<~RUBY
  class ClimitCli < Formula
    desc "Local AI usage monitoring, budgets and handoffs"
    homepage "#{repo}"
    version "#{version}"
    license "MIT"

RUBY
{ "macos" => "darwin", "linux" => "linux" }.each do |os, platform|
  formula << "  on_#{os} do\n"
  { "arm" => "arm64", "intel" => "x64" }.each do |cpu, arch|
    file = "climit-#{version}-#{platform}-#{arch}.tar.gz"
    formula << "    on_#{cpu} do\n      url \"#{base}/#{file}\"\n      sha256 \"#{hashes.fetch(file)}\"\n    end\n"
  end
  formula << "  end\n\n"
end
formula << <<~'RUBY'.lines.map { |line| line.strip.empty? ? line : "  #{line}" }.join
  def install
    if (HOMEBREW_PREFIX/"Caskroom/climit").directory?
      odie "Uninstall the Climit cask before installing climit-cli. Both provide bin/climit."
    end
    bin.install "climit"
  end

  test do
    assert_equal "climit #{version}", shell_output("#{bin}/climit version").strip
  end
RUBY
formula << "end\n"
FileUtils.mkdir_p(%w[Casks Formula])
File.write("Casks/climit.rb", cask)
File.write("Formula/climit-cli.rb", formula)
