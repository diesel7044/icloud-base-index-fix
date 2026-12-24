#!/bin/zsh
# Check that Rust source, scripts, packaging files, Cargo.toml and license files are strict ASCII.
# Prints every file and line with a byte above 0x7F and exits 1 if any exist.
#
#   zsh scripts/check-ascii.sh
set -uo pipefail
here=${0:A:h}
repo=${here:h}
paths=("$repo/src" "$repo/assets/installer" "$repo/Cargo.toml"
       "$repo/THIRD-PARTY-LICENSES.md"
       "$repo/scripts/build.sh" "$repo/scripts/build-universal.sh"
       "$repo/scripts/check-ascii.sh"
       "$repo/scripts/mkicon.sh"
       "$repo/scripts/pkg-check.sh")
/usr/bin/perl -e '
  use File::Find;
  my @files;
  find(sub {
    return unless -f $_;
    return if $_ eq ".DS_Store";
    return unless /\.(rs|sh|zsh|toml|html|plist|md)$/;
    push @files, $File::Find::name;
  }, @ARGV);
  push @files, $ARGV[-1] if -f $ARGV[-1];
  my $bad = 0;
  my %seen;
  for my $f (@files) {
    next if $seen{$f}++;
    open(my $fh, "<:raw", $f) or do {
      print "$f: cannot read\n";
      $bad++;
      next;
    };
    my $n = 0;
    while (my $line = <$fh>) {
      $n++;
      if ($line =~ /[^\x00-\x7F]/) {
        my $s = $line;
        $s =~ s/\s+$//;
        print "$f:$n: $s\n";
        $bad++;
      }
    }
    close $fh;
  }
  exit($bad ? 1 : 0);
' "${paths[@]}"
