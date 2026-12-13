# Exercise the generated install guards in the disposable release fixture.
require "pathname"
require "fileutils"
HOMEBREW_PREFIX = Pathname.pwd/"prefix"

class Recipe
  %i[name version sha256 url desc homepage uninstall caveats app binary license on_macos on_linux test].each do |key|
    define_singleton_method(key) { |*args| }
  end
  def self.preflight_steps(&block)
    define_method(:check, &block)
  end
  def self.appdir
    "/Applications"
  end
  def run(exe, args:)
    paths = args.map { |arg| arg.gsub("{{HOMEBREW_PREFIX}}", HOMEBREW_PREFIX.to_s) }
    raise "Both provide bin/climit" unless system(exe, *paths)
  end
  def odie(message)
    raise message
  end
end
class Formula < Recipe
  def bin
    Class.new { def install(*) end }.new
  end
end
def cask(_name, &block)
  Recipe.instance_eval(&block)
end
def must_conflict
  yield
  abort "Conflicting install accepted"
rescue RuntimeError => e
  raise unless e.message.include?("Both provide bin/climit")
end
load "Casks/climit.rb"
load "Formula/climit-cli.rb"
Recipe.new.check
ClimitCli.new.install
cli = HOMEBREW_PREFIX/"opt/climit-cli/bin/climit"
cli.dirname.mkpath
cli.write("fixture")
must_conflict { Recipe.new.check }
cli.unlink
(HOMEBREW_PREFIX/"Caskroom/climit").mkpath
must_conflict { ClimitCli.new.install }
